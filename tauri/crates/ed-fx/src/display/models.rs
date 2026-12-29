//! FXR Model particles draw in one instanced batch per submesh. RichModel
//! particles retain their FLVER materials and can each be at a different pose.
use std::collections::{hash_map::Entry, HashMap};
use std::sync::Arc;

use sb_containers::ReadOptions;
use sb_contract::Result;
use sb_fxmodel::fx_runtime::{FxAppearance, FxAppearanceDef, FxModelInstance, FxParticleOutput};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_render::animation::{ModelAnimator, Skin};
use sb_render::flver_materials::{FlverMaterial, MaterialTexture};
use sb_render::flver_model::{ModelData, ModelResource};
use sb_render::fx::{Batch, Material, ModelParticle, Submesh};
use sb_render::mesh_proxies::{HasMeshes, MeshLook, MeshProxy, MeshSource};
use sb_render::viewport_host::Stage;
use sb_resources::animation_data::{AnimatedModel, AnimationPackage, ModelKind, ModelRig};
use sb_viewport::BoundingBox;

use super::{failed, Stats, View};

pub(super) type AnimationKey = (i32, i32, i32);

pub(super) struct Animation {
    package: Arc<AnimationPackage>,
    rig: Arc<ModelRig>,
    index: usize,
}

impl Animation {
    pub fn load(
        key: AnimationKey,
        model: &ModelResource,
        path: &VfsPath,
        project: &ProjectModel,
        options: &ReadOptions,
    ) -> Option<Self> {
        let source = AnimatedModel {
            kind: ModelKind::Asset,
            name: &format!("s{:05}", key.1),
            container: path,
            animation_source: None,
        };
        let package =
            AnimationPackage::load(project.files.fs(), project.descriptor.project_type, options, &source).ok()??;
        let index = package.find_animation(key.2).unwrap_or(0);
        package.clip(index)?;
        let rig = match model.data.as_ref()? {
            ModelData::Flver0(f) => ModelRig::from_flver0(f),
            ModelData::Flver2(f) => ModelRig::from_flver2(f),
        }
        .ok()?;
        Some(Self { package: Arc::new(package), rig: Arc::new(rig), index })
    }

    fn start(&self, stage: &Stage) -> Option<(ModelAnimator, Arc<Skin>)> {
        let mut animator = ModelAnimator::with_package(self.rig.clone(), self.package.clone());
        if !animator.play(self.index) {
            return None;
        }
        animator.set_playing(false);
        let skin = Skin::new(&stage.card.resources.bones, self.rig.clone()).ok()?;
        Some((animator, skin))
    }
}

const LIMIT: usize = 200;

enum Renderer {
    Effect { pieces: Vec<Piece>, instances: Vec<(f32, FxModelInstance)>, blend: u32 },
    Rich { proxies: Vec<Rich>, used: usize },
}

struct Rich {
    proxy: MeshProxy,
    animation: Option<(ModelAnimator, Arc<Skin>)>,
}

struct Piece {
    batch: Batch<ModelParticle>,
    layout: Submesh,
    material: Material,
}

fn lit(material: &FlverMaterial) -> bool {
    let no_light = |name: &str| name.to_ascii_lowercase().contains("nolight");
    !no_light(&material.name)
        && !material
            .definition
            .as_ref()
            .is_some_and(|d| no_light(&d.shader_name) || d.params.first("GXFT_InvalidLighting", 0.) != 0.)
}

#[derive(Default)]
pub(super) struct Models {
    groups: HashMap<usize, Renderer>,
}

impl Models {
    pub fn start(&mut self) {
        for group in self.groups.values_mut() {
            match group {
                Renderer::Effect { instances, .. } => instances.clear(),
                Renderer::Rich { used, .. } => *used = 0,
            }
        }
    }

    pub fn add(&mut self, view: &View, look: &FxAppearanceDef, p: &FxParticleOutput, stats: &mut Stats) -> Result<()> {
        let FxAppearance::Model(def) = &look.content else { return Ok(()) };
        let Some(model) = view.files.models.get(&def.model) else { return Ok(()) };
        let key = std::ptr::from_ref(look) as usize;
        let group = match self.groups.entry(key) {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => {
                let mut pieces = Vec::new();
                if def.is_effect_colored() {
                    for layout in Submesh::of(model) {
                        let loaded = &model.materials[model.meshes[layout.number].material];
                        let texture = loaded
                            .texture(MaterialTexture::Albedo(0))
                            .and_then(|h| h.get())
                            .map_or(0, |r| u32::from(r.slot.index()));
                        let material = Material {
                            textures: [texture, 0, 0],
                            columns: def.columns.max(1) as u32,
                            total_frames: def.total_frames.max(1) as u32,
                            flags: if lit(loaded.material()) { Material::LIT } else { 0 },
                            ..Default::default()
                        };
                        let batch = Batch::model(&view.stage.scene, &layout).map_err(failed)?;
                        pieces.push(Piece { batch, layout, material });
                    }
                }
                e.insert(if pieces.is_empty() {
                    Renderer::Rich { proxies: Vec::new(), used: 0 }
                } else {
                    Renderer::Effect { pieces, instances: Vec::new(), blend: 2 }
                })
            }
        };
        let used = match group {
            Renderer::Effect { instances, .. } => instances.len(),
            Renderer::Rich { used, .. } => *used,
        };
        if used >= LIMIT {
            return Ok(());
        }
        let Some(particle) = def.evaluate(p, view.eye, view.forward, view.host) else { return Ok(()) };
        stats.models += 1;
        match group {
            Renderer::Effect { instances, blend, .. } => {
                if instances.is_empty() {
                    *blend = def.blend_mode_at(p, view.host).clamp(0, 7) as u32;
                }
                instances.push((particle.world.translation().distance_squared(view.eye), particle));
            }
            Renderer::Rich { proxies, used } => {
                if *used == proxies.len() {
                    let source = MeshSource::parts(model.parts().iter().cloned());
                    let proxy = MeshProxy::new(&view.stage.scene, [source], MeshLook::default());
                    let animation = view
                        .files
                        .animations
                        .get(&(def.model, def.anibnd, def.animation))
                        .and_then(|a| a.start(view.stage));
                    if let Some((_, skin)) = &animation {
                        proxy.change_source(0, |source| source.pose = Some(skin.clone()));
                    }
                    proxies.push(Rich { proxy, animation });
                }
                let instance = &mut proxies[*used];
                *used += 1;
                if let Some((animator, skin)) = &mut instance.animation {
                    animator.seek(def.animation_time(p.particle, animator.duration()));
                    animator.update(0.);
                    skin.update(animator);
                }
                instance.proxy.change(|options| {
                    options.world = particle.world;
                    options.visible = true;
                    let c = particle.color;
                    options.tint = look.source.map(|_| [c.x, c.y, c.z, c.w]);
                });
            }
        }
        Ok(())
    }

    pub fn finish(&mut self, brightness: f32) -> Result<()> {
        for group in self.groups.values_mut() {
            match group {
                Renderer::Rich { proxies, used } => {
                    for p in &proxies[*used..] {
                        if p.proxy.look().visible {
                            p.proxy.change(|l| l.visible = false);
                        }
                    }
                }
                Renderer::Effect { pieces, instances, blend } => {
                    instances.sort_by(|a, b| b.0.total_cmp(&a.0));
                    for piece in pieces {
                        piece.material.blend = *blend;
                        piece.material.brightness = brightness;
                        if piece.batch.look().material != piece.material {
                            piece.batch.change(|look| look.material = piece.material);
                        }
                        let mut bounds = None::<BoundingBox>;
                        let data: Vec<_> = instances
                            .iter()
                            .map(|(_, p)| {
                                let world = piece.layout.local_transform * p.world;
                                let b = piece.layout.bounds.transform(&world);
                                bounds = Some(bounds.map_or(b, |old| old.combine(b)));
                                ModelParticle { world, color: p.color, uv_offset: p.uv_offset, frame: p.frame }
                            })
                            .collect();
                        piece.batch.set_particles(&data, bounds.unwrap_or_default()).map_err(failed)?;
                    }
                }
            }
        }
        Ok(())
    }
}
