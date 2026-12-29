//! One independently posed Lua viewer character. Clips animate a private
//! Drive. Placement is the accumulated motion of *completed* clips, while
//! the skin also sees the root motion of the clip currently playing.
use super::geometry::{facing, flat, Pose};
use super::locomotion::Locomotion;
use super::player::Motion;
use crate::sim::{LuaModelSource, LuaNpc};
use ed_preview::animation::{Actor, Drive, Source};
use ed_preview::composition::Appearance;
use sb_contract::{AppError, Result, TaskContext};
use sb_io::{Matrix4x4, Vector3};
use sb_project::locators::textures;
use sb_project::project_model::ProjectModel;
use sb_render::animation::{Layer, ModelAnimator, Movement};
use sb_render::editor::Assets;
use sb_render::resources::{Kind, Kinds, LoadOptions};
use sb_render::viewport_host::Stage;
use sb_resources::animation_data::{AnimationPackage, Clip, ModelKind, RootMotionScale};
use sb_settings::LuaEditorSettings;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Character {
    pub name: String,
    pub source: Option<LuaModelSource>,
}

impl Character {
    pub fn direct(name: String) -> Self {
        Self { name, source: None }
    }

    pub fn animations(&self) -> &str {
        self.source.as_ref().map_or(&self.name, |s| &s.animations)
    }

    pub fn model(&self) -> &str {
        self.source.as_ref().map_or(&self.name, |s| &s.model)
    }

    pub fn load(&self, cx: &TaskContext, assets: &Assets, stage: &Stage, project: &ProjectModel) -> Result<Body> {
        let name = self.model();
        let entry = project
            .locator
            .files()
            .iter()
            .find(|file| file.extension.as_ref() == "chrbnd" && file.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| AppError::refused(format!("Missing character model {name}")))?;
        let mut source = Source::new(name, ModelKind::Character, entry.path.clone());
        let animations = self.animations();
        if animations != name {
            source.animation_source = Some(animations.to_owned());
        }
        if let Some(texture) = self.source.as_ref().map(|s| &s.textures).filter(|s| *s != name) {
            let pool = assets.resources.default_pool();
            let textures = textures::character_textures(project, texture);
            let options =
                LoadOptions { kinds: Kinds::of(Kind::Texture), job: Some(name.to_owned()), ..Default::default() };
            pool.load_assets(&[textures], &options, false);
        }
        let actor = Actor::load(cx, assets, stage, source, &Appearance::default())?;
        let package = actor.package(cx, assets)?;
        let clips = Locomotion::new(&project.aliases, animations, |id| {
            package.as_ref().is_some_and(|p| p.find_animation(id as i32).is_some())
        });
        let forward = package.as_deref().and_then(|p| forward(p, clips)).unwrap_or(-Vector3::UNIT_Z);
        let drive = if let Some(package) = package {
            let animator = ModelAnimator::with_package(actor.rig.clone(), package);
            let mut drive = actor.drive(cx, assets, animator)?;
            drive.bind();
            Some(drive)
        } else {
            None
        };
        Ok(Body {
            actor,
            drive,
            clips,
            placement: Matrix4x4::IDENTITY,
            forward,
            blend: None,
            offsets: vec![],
            character: self.clone(),
        })
    }
}

fn forward(package: &AnimationPackage, clips: Locomotion) -> Option<Vector3> {
    [clips.forward, clips.run].into_iter().find_map(|id| {
        let clip = package.clip(package.find_animation(id as i32)?)?;
        let motion = clip.root_motion.as_ref()?;
        let travel = flat(motion.sample(clip.duration, RootMotionScale::ONE).translation());
        (travel.length_squared() > 1e-4).then(|| travel.normalize())
    })
}

struct Blend {
    clip: Arc<Clip>,
    elapsed: f32,
    time: f32,
    duration: Option<f32>,
}

impl Blend {
    fn layer(&self, weight: f32) -> Layer {
        Layer {
            clip: self.clip.clone(),
            time: (self.time + self.elapsed).min(self.clip.duration),
            weight,
            additive: false,
            bone_weights: None,
            underlay: false,
        }
    }
}

pub(super) struct Body {
    pub character: Character,
    pub actor: Actor,
    pub placement: Matrix4x4,
    pub forward: Vector3,
    drive: Option<Drive>,
    clips: Locomotion,
    blend: Option<Blend>,
    offsets: Vec<i32>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Playing {
    pub id: i64,
    pub time: f32,
    pub duration: f32,
}

impl Body {
    pub fn set_offsets(&mut self, npc: Option<&LuaNpc>) {
        self.offsets.clear();
        if let Some(npc) = npc {
            self.offsets.extend(npc.animation_offsets.iter().map(|(id, _)| *id));
        }
    }

    fn animator(&self) -> Option<&ModelAnimator> {
        self.drive.as_ref().map(|drive| &drive.animator)
    }

    pub fn world(&self) -> Matrix4x4 {
        self.animator().filter(|a| a.movement().apply_root).map_or(self.placement, |a| a.root_motion() * self.placement)
    }

    pub fn current(&self) -> Option<Playing> {
        let animator = self.animator()?;
        let id = animator.package()?.animations().get(animator.animation()?)?.id;
        Some(Playing { id: i64::from(id % 1_000_000_000), time: animator.time(), duration: animator.duration() })
    }

    pub fn map_clip(&self, id: i64) -> Option<i64> {
        let package = self.animator()?.package()?;
        self.offsets
            .iter()
            .copied()
            .chain([0])
            .map(|offset| id.wrapping_add(offset as i64))
            .find(|&id| package.find_animation(id as i32).is_some())
    }

    pub fn ready(&self) -> bool {
        self.drive.is_some()
    }

    pub fn dummy(&self, id: i32) -> Option<Matrix4x4> {
        let animator = self.animator()?;
        if id < 0 {
            return Some(Matrix4x4::from_translation(self.center()));
        }
        animator.dummy(id).map(|world| world * self.placement)
    }

    pub fn center(&self) -> Vector3 {
        if let Some(animator) = self.animator() {
            for name in ["Spine1", "Spine", "Pelvis", "Master"] {
                let Some(node) = animator.rig().find_node(name).and_then(|i| animator.nodes().get(i)) else { continue };
                return node.translation().transform(&self.placement);
            }
        }
        self.world().translation() + Vector3::UNIT_Y
    }

    pub fn advance(&mut self, dt: f32) {
        let Some(drive) = self.drive.as_mut() else { return };
        let animator = &mut drive.animator;
        let time = animator.time();
        animator.update(dt);
        let mut movement = animator.movement();
        if movement.apply_root && animator.looping && animator.time() < time - 1e-4 {
            if let Some(root) = animator.clip().and_then(|clip| clip.root_motion.as_ref()) {
                let mut cycle = root.sample(animator.duration(), movement.scale);
                if movement.turn != 0.0 {
                    let pivot = cycle.translation();
                    cycle = cycle
                        * (Matrix4x4::from_translation(-pivot)
                            * Matrix4x4::from_rotation_y(movement.turn)
                            * Matrix4x4::from_translation(pivot));
                }
                self.placement = cycle * movement.offset * self.placement;
                movement.turn = 0.0;
                movement.offset = Matrix4x4::IDENTITY;
                animator.set_movement(movement);
                animator.update(0.0);
            }
        }
    }

    /// A TAE blend duration is frozen once its metadata is known. An
    /// explicit zero overrides the fallback. Keep the outgoing clip moving.
    pub fn publish(&mut self, dt: f32, settings: &LuaEditorSettings, tae: Option<Option<f32>>, visible: bool) {
        if let Some(drive) = &mut self.drive {
            let animator = &mut drive.animator;
            if let Some(from) = &mut self.blend {
                let default = settings.LuaEditor_Blend_Default_Time.max(0.0);
                if let Some(value) = tae {
                    from.duration.get_or_insert(value.unwrap_or(default).max(0.0));
                }
                let duration = from.duration.unwrap_or(default);
                from.elapsed += dt;
                if settings.LuaEditor_Blend_Animations && from.elapsed < duration && animator.clip().is_some() {
                    animator.set_layers(&[from.layer(1.0 - from.elapsed / duration)]);
                } else {
                    self.blend = None;
                    animator.set_layers(&[]);
                }
            }
            animator.update(0.0);
            drive.publish();
        }
        self.actor.show(visible, self.placement, 1.0);
    }
}

impl Motion for Body {
    fn pose(&self) -> Pose {
        Pose::of(self.world(), self.forward)
    }

    fn locomotion(&self) -> Locomotion {
        self.clips
    }

    fn carry(&mut self) {
        self.placement = self.world();
        if let Some(drive) = &mut self.drive {
            drive.animator.set_playing(false);
            drive.animator.set_movement(Movement::default());
            drive.animator.update(0.0);
        }
    }

    fn face(&mut self, point: Vector3) {
        self.carry();
        let feet = self.placement.translation();
        let d = flat(point - feet);
        if d.length_squared() >= 1e-6 {
            self.placement = facing(feet, d.normalize(), self.forward);
        }
    }

    fn turn(&mut self, radians: f32) {
        if let Some(drive) = &mut self.drive {
            let mut movement = drive.animator.movement();
            movement.turn += radians;
            drive.animator.set_movement(movement);
        }
    }

    fn play(&mut self, clip: i64, looping: bool) -> bool {
        let Some(id) = self.map_clip(clip) else { return false };
        let Some(old) = self.animator() else { return false };
        let Some(index) = old.package().and_then(|p| p.find_animation(id as i32)) else { return false };
        let previous = old.clip().filter(|c| c.duration > 0.0).map(|clip| Blend {
            clip: clip.clone(),
            elapsed: 0.0,
            time: old.time(),
            duration: None,
        });
        if old.movement().apply_root {
            self.carry();
        }
        let Some(drive) = self.drive.as_mut() else { return false };
        let a = &mut drive.animator;
        if !a.play(index) {
            return false;
        }
        self.blend = previous;
        a.looping = looping;
        a.set_movement(Movement { apply_root: true, ..Default::default() });
        if let Some(from) = &self.blend {
            a.set_layers(&[from.layer(1.0)]);
        }
        a.update(0.0);
        true
    }

    fn ended(&self) -> bool {
        self.animator().is_some_and(|a| !a.looping && (!a.is_playing() || a.time() >= a.duration() - 1e-4))
    }
}
