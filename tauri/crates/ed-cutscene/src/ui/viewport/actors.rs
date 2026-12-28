//! Meshes are shared across adjacent cuts when the model and costume
//! still agree. Each actor has its own transform, skinning and materials.
//! A worker stages its drive without disturbing an actor still on screen.
use super::{
    poses::{self, Anchors, Role},
    vertices::Animation,
};
use crate::{
    core::placement::Placement,
    ui::scene::{is_character, is_human},
};
use ed_map::scene::backdrop::npc_masks;
use ed_preview::{
    animation::{Actor, Drive, Source},
    composition::{Appearance, Characters},
    wardrobe::Dressing,
};
use sb_contract::{AppError, Project, Result, TaskContext};
use sb_io::Matrix4x4;
use sb_project::locators::models;
use sb_render::{animation::ModelAnimator, editor::Assets, resources::Pool, viewport_host::Stage};
use sb_resources::animation_data::ModelKind;
use sb_settings::Localization;
use sb_viewport::BoundingBox;
use serde::Serialize;
use std::sync::Arc;
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Costume {
    appearance: Appearance,
    masks: Option<Vec<bool>>,
}
impl Costume {
    pub fn of(p: &Project, role: &Role, player: &Dressing) -> Self {
        let dress = || {
            let characters = Characters::of(p).ok()?;
            if role.dress_as_player {
                Some(player.resolve(&characters, None))
            } else {
                Some(characters.of_row(role.chara_init, None))
            }
        };
        let human = role.model.as_deref().is_some_and(is_human);
        Self {
            appearance: if human { dress().unwrap_or_default() } else { Appearance::default() },
            masks: role.cast.as_ref().and_then(|e| npc_masks(p, e.npc_param)),
        }
    }
}

#[derive(Clone)]
pub(super) struct Instance {
    actor: Arc<Actor>,
    costume: Costume,
}
pub(super) struct Performer {
    pub model: Instance,
    drive: Drive,
    anchors: Anchors,
}
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub(super) enum ActorState {
    NoModel,
    ModelsOff,
    NoSkeleton,
    Failed(String),
    Loaded { mapped: usize, nodes: usize },
}

impl Performer {
    fn prepare(
        cx: &TaskContext,
        assets: &Assets,
        stage: &Stage,
        role: &Role,
        costume: Costume,
        name: &str,
        pool: &mut Vec<Instance>,
    ) -> Result<Self> {
        let track = role.track.as_ref().ok_or_else(|| AppError::not_found("The actor has no track"))?;
        let model = if let Some(slot) = pool.iter().position(|old| old.actor.name == name && old.costume == costume) {
            pool.swap_remove(slot)
        } else {
            let project = assets.resources.default_pool().project();
            let (kind, descriptor) = if is_character(name) {
                (ModelKind::Character, models::character(project, name))
            } else {
                (ModelKind::Asset, models::object(project, name))
            };
            let path = descriptor.container(project).ok_or_else(|| {
                let words = cx.shared().get::<Localization>();
                AppError::not_found(words.format("CUTSCENE_Actor_No_Model", &[&name]))
            })?;
            let source = Source::new(name, kind, path);
            let actor = Actor::load(cx, assets, stage, source, &costume.appearance)?;
            actor.masks(costume.masks.as_deref(), &[], [false; 2]);
            Instance { actor: Arc::new(actor), costume }
        };
        let actor = &model.actor;
        let skeleton = poses::without_prefix(track);
        let anchors = Anchors::for_rig(actor.rig.clone(), &skeleton);
        let mut animator = ModelAnimator::new(actor.rig.clone(), &skeleton, None);
        animator.show(track.clip.clone().map(Arc::new));
        let drive = actor.drive(cx, assets, animator)?;
        Ok(Self { model, drive, anchors })
    }

    pub fn load(
        cx: &TaskContext,
        assets: &Assets,
        stage: &Stage,
        role: &Role,
        costume: Option<Costume>,
        pool: &mut Vec<Instance>,
    ) -> Result<(Option<Self>, ActorState)> {
        let Some(name) = role.model.as_deref() else { return Ok((None, ActorState::NoModel)) };
        let Some(costume) = costume else { return Ok((None, ActorState::ModelsOff)) };
        if role.track.is_none() {
            return Ok((None, ActorState::NoSkeleton));
        }
        match Self::prepare(cx, assets, stage, role, costume, name, pool) {
            Ok(actor) => {
                let mapped = actor.drive.animator.mapped_node_count();
                let nodes = actor.model.actor.rig.nodes().len();
                Ok((Some(actor), ActorState::Loaded { mapped, nodes }))
            }
            Err(error) => {
                cx.check()?;
                Ok((None, ActorState::Failed(error.message)))
            }
        }
    }
    pub fn bind(&mut self) {
        self.drive.bind()
    }
    pub fn detach(&mut self) {
        self.drive.unbind();
        self.model.actor.show(false, Matrix4x4::IDENTITY, 1.);
    }
    pub fn bounds(&self, role: &Role, placements: &[Placement], frame: f32) -> Option<BoundingBox> {
        let world = self.anchors.mesh_world(role, frame, role.cut_root(placements, frame));
        self.model.actor.local_bounds().map(|bounds| bounds.transform(&world))
    }
    pub fn has_dummy(&self, dummy: i32) -> bool {
        self.model.actor.rig.find_dummy(dummy).is_some()
    }
    pub fn at(&self, role: &Role, dummy: i32, frame: f32, root: Matrix4x4) -> Matrix4x4 {
        self.anchors.at(role, dummy, frame, root)
    }
    pub fn draw(
        &mut self,
        role: &Role,
        placements: &[Placement],
        offset: Matrix4x4,
        frame: f32,
        animation: Option<&Animation>,
        pool: &Pool,
    ) {
        let visible = role.visible.at(frame);
        let root = offset * role.cut_root(placements, frame);
        let world = self.anchors.mesh_world(role, frame, root);
        if visible {
            if let Some(clip) = self.drive.animator.clip() {
                let time = frame.clamp(0., clip.frame_count.saturating_sub(1) as f32) * clip.frame_duration;
                self.drive.animator.seek(time);
                self.drive.update(0.);
            }
            Animation::apply(animation, frame, &self.model.actor.materials, pool);
        }
        self.model.actor.show(visible, world, 1.);
    }
}
