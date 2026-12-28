//! Keep model loads separate from the per-frame animator and interpreter.
//! Characters can change while their model, TAE or FX resources are loading.
use super::{
    character::{Body, Character},
    geometry::{Placement, Scene},
    player::{self, Motion, Player},
    time::{self, Time},
    walking::Walking,
};
use crate::sim::{LuaNpc, LuaSimulation};
use sb_contract::Project;
use sb_io::{Matrix4x4, Vector3};
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, LuaEditorSettings, Settings};
use sb_viewport::BoundingBox;

#[derive(Clone, Default, Debug, PartialEq)]
pub(super) struct Picks {
    pub character: Option<Character>,
    pub target: Option<Character>,
    pub npc: Option<u32>,
    pub think: Option<u32>,
}

#[derive(Default)]
pub(super) struct Actors {
    pub picks: Picks,
    pub npc: Option<LuaNpc>,
    pub body: Option<Body>,
    pub target: Option<Body>,
    pub placement: Placement,
    pub player: Player,
    pub time: Time,
    pub walking: Option<Walking>,
    pub problem: Option<String>,
    pub frame_pending: bool,
    pub fresh: bool,
}

impl Actors {
    pub fn think(&self) -> Option<u32> {
        self.picks.think.or_else(|| self.npc.as_ref()?.think_row)
    }
    pub fn variation(&self) -> Option<i32> {
        self.npc.as_ref()?.behavior_variation
    }
    pub fn scene(&self) -> Scene {
        Scene {
            character: self.body.as_ref().map(Body::pose),
            target: self.target.as_ref().map(Body::pose),
            placement: self.placement,
        }
    }
    pub fn place(&mut self) {
        let pose = self.scene().character.unwrap_or_default();
        if let Some(target) = &mut self.target {
            target.placement = self.placement.place(pose, target.forward);
        }
    }
    pub fn drag(&mut self, feet: Vector3) {
        let pose = self.scene().character.unwrap_or_default();
        if let Some(target) = &mut self.target {
            target.placement = self.placement.drag(pose, target.forward, feet);
        }
    }
    pub fn walk(&mut self, feet: Vector3, front: Vector3) {
        let pose = self.scene().character.unwrap_or_default();
        let local = self.target.as_ref().map(|body| body.forward);
        if let Some(world) = self.placement.walk(pose, local, feet, front) {
            if let Some(target) = &mut self.target {
                target.placement = world;
            }
        }
    }

    pub fn bounds(&self) -> Option<BoundingBox> {
        let bounds = |body: &Body| body.actor.bounds();
        [self.body.as_ref(), self.target.as_ref()].into_iter().flatten().filter_map(bounds).reduce(BoundingBox::combine)
    }
    pub fn idle(&mut self) {
        if let Some(body) = &mut self.body {
            self.player.idle(body);
        } else {
            self.player.stop();
        }
    }
    pub fn reset_positions(&mut self) {
        if let Some(body) = &mut self.body {
            body.carry();
            body.placement = Matrix4x4::IDENTITY;
        }
        self.idle();
        self.place();
    }
    pub fn install(&mut self, mut body: Body, prepared: time::Prepared) {
        body.set_offsets(self.npc.as_ref());
        self.player.idle(&mut body);
        self.time.reset();
        self.time.prepared = prepared;
        self.body = Some(body);
        self.fresh = true;
        self.frame_pending = true;
        self.place();
    }
    pub fn install_target(&mut self, mut target: Body) {
        target.play(target.locomotion().idle, true);
        self.target = Some(target);
        self.frame_pending = true;
        self.place();
    }
    pub fn frame<'a>(&'a mut self, simulation: &'a mut LuaSimulation) -> Option<(&'a mut Player, player::Frame<'a>)> {
        let point = self.scene().point();
        let velocity = self.npc.as_ref().and_then(|npc| npc.turn_velocity);
        Some((&mut self.player, player::Frame { actor: self.body.as_mut()?, simulation, point, velocity }))
    }
    pub fn animate(&mut self, dt: f32) {
        for body in [&mut self.body, &mut self.target].into_iter().flatten() {
            body.advance(dt);
        }
    }
    pub fn play(&mut self, p: &Project, dt: f32, settings: &Settings, simulation: &mut LuaSimulation) {
        let turn = self.time.turn(self.body.as_ref().and_then(Body::current));
        if let Some((player, mut frame)) = self.frame(simulation) {
            player.update(&mut frame, turn, dt);
        }
        let words = p.shared.get::<Localization>();
        let model = p.parts.get::<ProjectModel>().ok();
        let target = self.target.as_ref().map_or_else(|| self.scene().point() + Vector3::UNIT_Y, Body::center);
        let frame = self.body.as_ref().zip(model).map(|(body, project)| time::Frame {
            body,
            target,
            variation: self.variation(),
            game: project.descriptor.project_type,
            settings,
            words: &words,
        });
        self.time.update(dt, frame);
    }
    pub fn publish(&mut self, dt: f32, cfg: &LuaEditorSettings) {
        if let Some(walk) = &mut self.walking {
            walk.expire(self.time.now);
        }
        if let Some(body) = &mut self.body {
            body.publish(dt, cfg, self.time.blend(body.current()), true);
            let masks = self.npc.as_ref().and_then(|npc| npc.masks.as_ref()).map(|a| a.as_slice());
            body.actor.masks(masks, &self.time.masks(), [false; 2]);
        }
        if let Some(target) = &mut self.target {
            target.publish(dt, cfg, Some(None), cfg.LuaEditor_Display_Target && self.walking.is_none());
        }
    }
}
