//! A cutscene effect follows the parent timeline's actor and dummy,
//! or the offset event on that timeline. During a seek the simulation
//! asks for past transforms, not just the currently displayed pose.
use super::{actors::Performer, snapshot::Script};
use crate::{
    core::{
        placement::{to_matrix, Placement},
        Timeline,
    },
    ui::{links::integer, scene::Scene},
};
use sb_contract::{Project, Result, TaskContext};
use sb_io::{Matrix4x4, Vector3};
use sb_render::{
    editor::Assets,
    fx::effects::{Cue, Library, Player, Provider, Stats},
    viewport_host::Stage,
};
use std::{collections::HashSet, sync::Arc};

#[derive(Clone, Copy)]
enum Anchor {
    Actor(u32),
    Placement(usize),
    Origin,
}
impl Anchor {
    fn of(scene: &Scene<'_>, timeline: &Timeline) -> Self {
        let Some(parent) = scene.cut.parent_of(timeline) else {
            return Self::Origin;
        };
        for e in &parent.events {
            if let Some(id) = e.resource.id().filter(|&id| scene.actors.iter().any(|a| a.resource.id == id)) {
                return Self::Actor(id);
            }
        }
        let index = scene.placements.iter().position(|p| parent.events.iter().any(|e| p.offset == Some(e.id)));
        index.map_or(Self::Origin, Self::Placement)
    }
}

#[derive(Clone)]
pub(super) struct Trigger {
    id: i32,
    event: i32,
    timeline: usize,
    start: f32,
    end: f32,
    seed: u32,
    dummy: i32,
    local: Matrix4x4,
    anchor: Anchor,
}
impl Trigger {
    pub fn read(scene: &Scene<'_>) -> Vec<Self> {
        let mut all = vec![];
        let fps = scene.content.framerate();
        for (index, timeline) in scene.cut.timelines.iter().enumerate() {
            let parent = std::cell::OnceCell::new();
            for event in &timeline.events {
                let e = &event.data;
                let Some(id) = integer(&e.parameters, "sfxId").filter(|id| *id > 0) else {
                    continue;
                };
                let dummy = integer(&e.parameters, "dmypolyId").unwrap_or(-1);
                let local =
                    e.transforms.first().map_or(Matrix4x4::IDENTITY, |t| to_matrix(t.translation, t.rotation, t.scale));
                let start = e.start_frame as f32;
                let end = start + e.duration.max(1) as f32;
                // As in FxCuePlayer, two simultaneous instances of the same
                // effect should have independent particle simulation seeds.
                let seed = (id as u32).wrapping_mul(0x9e3779b9)
                    ^ (e.id as u32).rotate_left(11)
                    ^ (e.start_frame as u32).rotate_right(7);
                let anchor = *parent.get_or_init(|| Anchor::of(scene, timeline));
                all.push(Self {
                    id,
                    event: e.id,
                    timeline: index,
                    dummy,
                    start: start / fps,
                    end: end / fps,
                    seed: seed | 1,
                    local,
                    anchor,
                });
            }
        }
        all
    }

    fn world_at(&self, frame: f32, placements: &[Placement], actor: &impl Fn(u32, i32, f32) -> Matrix4x4) -> Matrix4x4 {
        let anchor = match self.anchor {
            Anchor::Actor(id) => actor(id, self.dummy, frame),
            Anchor::Placement(index) => placements.get(index).map_or(Matrix4x4::IDENTITY, |p| p.at(frame)),
            Anchor::Origin => Matrix4x4::IDENTITY,
        };
        self.local * anchor
    }
}

pub(super) fn available(p: &Project) -> bool {
    p.shared.service::<dyn Provider>().is_some_and(|provider| provider.available(p))
}
pub(super) struct Effects {
    library: Arc<dyn Library>,
    triggers: Vec<Trigger>,
    fps: f32,
    pub player: Box<dyn Player>,
    pub stats: Stats,
}
impl Effects {
    pub fn load(
        cx: &TaskContext,
        assets: &Assets,
        stage: &Stage,
        triggers: Vec<Trigger>,
        fps: f32,
    ) -> Result<Option<Self>> {
        if triggers.is_empty() {
            return Ok(None);
        }
        let Some(provider) = cx.shared().service::<dyn Provider>() else {
            return Ok(None);
        };
        let mut ids = triggers.iter().map(|e| e.id).collect::<Vec<_>>();
        ids.sort_unstable();
        ids.dedup();
        let library = provider.load(cx, stage, assets, &ids)?;
        let mut player = library.clone().player(stage)?;
        player.configure(None, 20.);
        Ok(Some(Self { library, triggers, player, fps, stats: Stats::default() }))
    }
    pub fn count(&self) -> usize {
        self.triggers.len()
    }
    /// The effects library has finished indexing by publication time.
    /// Log one line per cue and one warning per missing effect ID.
    pub fn diagnose(&self, script: &Script, actors: &[Option<Performer>]) {
        let mut missing = HashSet::new();
        for event in &self.triggers {
            let anchor = match event.anchor {
                Anchor::Actor(id) => {
                    let Some(index) = script.roles.iter().position(|role| role.id == id) else { continue };
                    let name = &script.roles[index].name;
                    let dummy = event.dummy;
                    let attached = dummy >= 0 && actors[index].as_ref().is_some_and(|a| a.has_dummy(dummy));
                    let at = if attached { "found" } else { "root" };
                    format!("actor {name} dummy {dummy} ({at})")
                }
                Anchor::Placement(index) => format!("placement {}", script.placements[index].animation),
                Anchor::Origin => "origin".into(),
            };
            let start = (event.start * self.fps).round();
            let end = (event.end * self.fps).round();
            tracing::info!(
                "[Cutscene Editor] {} cut {}: effect {} event {} frames {start}..{end} on {anchor}, timeline {}",
                script.key.file,
                script.key.at,
                event.id,
                event.event,
                event.timeline
            );
            if !self.library.contains(event.id) && missing.insert(event.id) {
                tracing::info!("[Cutscene Editor] Effect {} isn't in the project's FX bank", event.id);
            }
        }
    }
    pub fn current(&self, p: &Project, stage: &Stage) -> bool {
        self.library.is_current(p, stage)
    }
    pub fn draw(
        &mut self,
        frame: f32,
        eye: Vector3,
        forward: Vector3,
        placements: &[Placement],
        actor: impl Fn(u32, i32, f32) -> Matrix4x4,
    ) -> Result<()> {
        let resolve = &actor;
        let fps = self.fps;
        let positions = self
            .triggers
            .iter()
            .map(|event| move |time| event.world_at(time * fps, placements, resolve))
            .collect::<Vec<_>>();
        let cues = self
            .triggers
            .iter()
            .zip(positions.iter())
            .map(|(e, world_at)| Cue { id: e.id, start: e.start, end: Some(e.end), seed: e.seed, world_at })
            .collect::<Vec<_>>();
        self.stats = self.player.frame(&cues, frame / fps, eye, forward)?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_replayed_effect_uses_the_actors_pose_at_the_particles_birth() {
        let event = Trigger {
            id: 10,
            event: 3,
            timeline: 1,
            start: 0.,
            end: 5.,
            seed: 3,
            dummy: 25,
            local: Matrix4x4::from_translation(Vector3::UNIT_X),
            anchor: Anchor::Actor(42),
        };
        let position = |actor, dummy, frame| {
            assert_eq!((actor, dummy), (42, 25));
            Matrix4x4::from_translation(Vector3::new(3., frame, 0.))
        };
        assert_eq!(event.world_at(2., &[], &position).translation(), Vector3::new(4., 2., 0.));
        assert_eq!(event.world_at(0.5, &[], &position).translation(), Vector3::new(4., 0.5, 0.));
    }
}
