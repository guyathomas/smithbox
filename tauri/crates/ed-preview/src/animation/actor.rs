//! A privately posed model, shared by animation, behavior and Time Act views.
//! Opening a second view makes a new pose and source filters. Nothing in a
//! project model or an equipment row is mutated by the playing animation.

use super::{Binding, Drive, Source, Target};
use crate::composition::{Appearance, Hand};
use crate::wardrobe::Clothes;
use sb_assets::flver::flver2::Flver2;
use sb_containers::{is_file, read_file_with};
use sb_contract::{AppError, Result, TaskContext};
use sb_io::Matrix4x4;
use sb_project::locators::textures;
use sb_project::project_model::{containers_game, read_options};
use sb_render::animation::ModelAnimator;
use sb_render::editor::Assets;
use sb_render::flver_materials::LoadedMaterial;
use sb_render::flver_model::ModelData;
use sb_render::mesh_proxies::{HasMeshes, MeshLook, MeshProxy, MeshSource};
use sb_render::resources::{AccessLevel, Container, Kind, Kinds, LoadContext, LoadOptions, Source as Resource};
use sb_render::viewport_host::Stage;
use sb_resources::animation_data::{AnimatedModel, AnimationPackage, GameBinder, ModelKind, ModelRig};
use sb_settings::{RenderFilter, Settings};
use sb_viewport::BoundingBox;
use std::sync::Arc;

pub struct Actor {
    pub name: String,
    pub rig: Arc<ModelRig>,
    pub target: Arc<Target>,
    body: Option<Arc<MeshProxy>>,
    parts: Option<Arc<MeshProxy>>,
    base_masks: Vec<Option<Vec<bool>>>,
    pub appearance: Appearance,
    pub mesh_count: usize,
    /// The actor owns these material records. A cutscene can animate their
    /// vertices without changing any other instance of the same model.
    pub materials: Vec<Arc<LoadedMaterial>>,
}

fn failed(error: impl std::fmt::Display) -> AppError {
    AppError::internal(error.to_string())
}

fn is_model(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let name = lower.strip_suffix(".dcx").unwrap_or(&lower);
    name.ends_with(".flver") || name.ends_with(".flv")
}

impl Actor {
    /// Read the FLVER and its rig together. Selecting a binder first tries
    /// the model named for it, then the first FLVER in file order.
    pub fn load(
        cx: &TaskContext,
        assets: &Assets,
        stage: &Stage,
        source: Source,
        appearance: &Appearance,
    ) -> Result<Self> {
        Self::load_with_body(cx, assets, stage, source, appearance, true)
    }

    /// The Time Act Editor can omit the base mesh and its textures while
    /// still posing the rig, dummy polys and any independently loaded parts.
    pub fn load_with_body(
        cx: &TaskContext,
        assets: &Assets,
        stage: &Stage,
        source: Source,
        appearance: &Appearance,
        load_body: bool,
    ) -> Result<Self> {
        let settings = cx.shared().get::<Settings>();
        assets.settings(&settings.viewport);
        let pool = assets.resources.default_pool();
        let project = pool.project();
        let game = project.descriptor.project_type;
        let options = read_options(containers_game(game)?, &settings);
        let bytes = project.files.fs().read(&source.container)?;
        let path = source.container.as_str();
        let binder;
        let (name, data) = if is_model(path) {
            (path, std::borrow::Cow::Borrowed(&bytes[..]))
        } else {
            binder = GameBinder::open(game, bytes.to_vec(), &options)?;
            let mut models = binder.files().iter().filter_map(|entry| {
                let name = entry.name.as_deref()?;
                is_model(name).then_some((name, entry))
            });
            let first = models.clone().next();
            let (name, file) = models
                .find(|(name, _)| super::layers::stem(name).eq_ignore_ascii_case(&source.name))
                .or(first)
                .ok_or_else(|| AppError::not_found(format!("No model in {path}")))?;
            (name, binder.read_file(file)?)
        };
        let entry = Resource {
            name: super::layers::stem(name).to_owned(),
            entry: name.to_owned(),
            container: Container::Project(source.container.clone()),
            order: 0,
        };
        let context = LoadContext {
            pool: pool.clone(),
            source: entry,
            access: AccessLevel::Full,
            connect_collision: false,
            compendium: None,
        };
        let (bytes, _) = sb_containers::unwrap_dcx(&data, &options)?;
        let id = &source.name;
        let look = MeshLook { visible: false, filter: RenderFilter::Meshes, ..Default::default() };
        let (rig, body, mesh_count, materials) = if load_body {
            let model = assets.models.load(&bytes, &context).map_err(failed)?;
            let rig = match &model.data {
                Some(ModelData::Flver2(flver)) => ModelRig::from_flver2(flver)?,
                Some(ModelData::Flver0(flver)) => ModelRig::from_flver0(flver)?,
                None => return Err(AppError::internal("The model was loaded without its rig")),
            };
            cx.check()?;
            let mut textures = vec![textures::system_textures()];
            if source.kind == ModelKind::Character {
                textures.push(textures::character_textures(project, id));
            } else {
                textures.push(textures::object_textures(id));
                if let Some(group) = id.get(..6).filter(|prefix| prefix.to_ascii_lowercase().starts_with("aeg")) {
                    textures.push(textures::asset_textures(group));
                }
            }
            let load = LoadOptions { kinds: Kinds::of(Kind::Texture), job: Some(id.clone()), ..Default::default() };
            pool.load_assets(&textures, &load, false);
            if !is_model(path) {
                pool.load_container(source.container.clone(), &load);
            }
            let mesh = MeshSource::parts(model.parts().iter().cloned());
            let body = Arc::new(MeshProxy::new(&stage.scene, [mesh], look.clone()));
            (rig, Some(body), model.meshes.len(), model.materials)
        } else {
            let rig = if is_file::<Flver2>(&bytes, &options) {
                ModelRig::from_flver2(&read_file_with(&bytes, &options)?.0)?
            } else {
                ModelRig::from_flver0(&read_file_with(&bytes, &options)?.0)?
            };
            cx.check()?;
            (rig, None, 0, Vec::new())
        };
        let equipment = Clothes::prepare(cx, appearance)?;
        let mut base_masks = vec![];
        let parts = equipment.draw(&assets.resources, &stage.scene, look, id, true).map(|character| {
            let mesh = Arc::new(character.proxy);
            for i in 0..equipment.parts.len() {
                base_masks.push(mesh.source_look(i).and_then(|look| look.filter.masks));
            }
            mesh
        });
        let name = source.name.clone();
        let mut target = Target::new(source, body.iter().map(|mesh| Binding::new(mesh, 0)).collect());
        if let Some(proxy) = &parts {
            target = target.with_parts(proxy, equipment.animated);
        }
        Ok(Self {
            name,
            rig: Arc::new(rig),
            target: Arc::new(target),
            body,
            parts,
            base_masks,
            appearance: appearance.clone(),
            mesh_count,
            materials,
        })
    }

    pub fn package(&self, cx: &TaskContext, assets: &Assets) -> Result<Option<Arc<AnimationPackage>>> {
        let project = assets.resources.default_pool().project();
        let game = project.descriptor.project_type;
        let options = read_options(containers_game(game)?, &cx.shared().get::<Settings>());
        let source = &self.target.source;
        let animated = AnimatedModel {
            kind: source.kind,
            name: &source.name,
            container: &source.container,
            animation_source: source.animation_source.as_deref(),
        };
        Ok(AnimationPackage::load(project.files.fs(), game, &options, &animated)?.map(Arc::new))
    }

    pub fn drive(&self, cx: &TaskContext, assets: &Assets, animator: ModelAnimator) -> Result<Drive> {
        let project = assets.resources.default_pool().project();
        let options = read_options(containers_game(project.descriptor.project_type)?, &cx.shared().get::<Settings>());
        let parts = self.target.load_parts(cx, project, &options)?;
        Drive::new(&assets.card.resources.bones, animator, self.target.meshes.clone(), &parts)
    }

    fn meshes(&self) -> impl Iterator<Item = &MeshProxy> {
        self.body.as_deref().into_iter().chain(self.parts.as_deref())
    }
    /// Model-space geometry before the first pose has been drawn. This also
    /// lets an editor frame a different sampled pose for a detached capture.
    pub fn local_bounds(&self) -> Option<BoundingBox> {
        self.meshes().filter_map(MeshProxy::local_bounds).reduce(BoundingBox::combine)
    }

    pub fn bounds(&self) -> Option<BoundingBox> {
        self.meshes().filter_map(MeshProxy::bounds).reduce(|a, b| a.combine(b))
    }

    pub fn show(&self, visible: bool, world: Matrix4x4, opacity: f32) {
        for mesh in self.meshes() {
            let current = mesh.look();
            if current.visible != visible || current.world != world || current.opacity != opacity {
                mesh.change(|look| {
                    look.visible = visible;
                    look.world = world;
                    look.opacity = opacity;
                });
            }
        }
    }

    /// Only the body and armor obey event masks. The same numbers on
    /// handheld objects have different meanings.
    pub fn masks(&self, base: Option<&[bool]>, overrides: &[Option<bool>], hidden: [bool; 2]) {
        let merge = |original: Option<&[bool]>| {
            let mut values = original.map(<[bool]>::to_vec);
            for (index, show) in overrides.iter().enumerate() {
                let Some(show) = show else { continue };
                let masks = values.get_or_insert_with(|| vec![true; 256]);
                if masks.is_empty() {
                    masks.resize(256, true)
                }
                if index >= masks.len() {
                    masks.resize(index + 1, false)
                }
                masks[index] = *show;
            }
            values
        };
        let update = |mesh: &MeshProxy, index: usize, hand: Option<Hand>, masks: Option<Vec<bool>>| {
            let visible = match hand {
                Some(Hand::Right) => !hidden[0],
                Some(Hand::Left) => !hidden[1],
                None => true,
            };
            if mesh.source_look(index).is_some_and(|look| look.visible != visible || look.filter.masks != masks) {
                mesh.change_source(index, |look| {
                    look.visible = visible;
                    look.filter.masks = masks;
                });
            }
        };
        if let Some(body) = &self.body {
            update(body, 0, None, merge(base));
        }
        let Some(mesh) = &self.parts else { return };
        for (i, (part, original)) in self.appearance.parts.iter().zip(&self.base_masks).enumerate() {
            let masks = if part.hand.is_some() { original.clone() } else { merge(original.as_deref()) };
            update(mesh, i, part.hand, masks);
        }
    }

    pub fn part_world(&self, part: usize) -> Option<Matrix4x4> {
        self.parts.as_ref()?.source_look(part).map(|look| look.attach)
    }
}
