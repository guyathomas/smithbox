//! Per-event FX placement and flight paths. Current pose anchors can move
//! with the actor, while single spawns stay at the original point.
use super::{
    magic::{Magic, Rows},
    prepare::Prepared,
    Scene,
};
use crate::playback::{
    anchors::Posed,
    effects::{cue, Effect},
    floor::Floors,
    resolve::Kind,
    Clock,
};
use crate::tae_data::TimeActDef;
use sb_contract::{Project, Result, TaskContext};
use sb_io::Matrix4x4;
use sb_render::{
    fx::effects::{Cue, Library, Player, Provider, Stats},
    viewport_host::Stage,
};
use sb_viewport::CameraView;
use std::{cell::Cell, sync::Arc};

struct Trigger {
    index: usize,
    event: Effect,
    spawned: Cell<Option<Matrix4x4>>,
}

impl Trigger {
    fn at(&self, time: f32, anchor: Option<Matrix4x4>) -> Matrix4x4 {
        let last = self.spawned.get();
        if let Some(world) = last.filter(|_| !self.event.follows && time > self.event.start + 1e-3) {
            return world;
        }
        let world = anchor.or(last).unwrap_or(Matrix4x4::IDENTITY);
        self.spawned.set(Some(world));
        world
    }
}

pub struct Effects {
    library: Arc<dyn Library>,
    pub player: Box<dyn Player>,
    pub magic: Option<Box<dyn Player>>,
    pub magic_count: usize,
    pub magic_stats: Stats,
    events: Vec<Trigger>,
    pub count: usize,
    pub stats: Stats,
}

pub fn available(p: &Project) -> bool {
    p.shared.service::<dyn Provider>().is_some_and(|f| f.available(p))
}

impl Effects {
    pub fn load(
        cx: &TaskContext,
        scene: &Scene,
        current: &Prepared,
        def: &TimeActDef,
        floors: &Floors,
        rows: Option<&Rows>,
    ) -> Result<Option<Self>> {
        let Some(take) = &current.take else { return Ok(None) };
        let Some(provider) = cx.shared().service::<dyn Provider>() else { return Ok(None) };
        let mut events = vec![];
        let mut ids = vec![];
        let material = cx.shared().get::<sb_settings::Settings>().time_act_editor.TimeActEditor_Floor_Material;
        for (index, event) in take.events.0.iter().enumerate() {
            if !current.visuals.get(&event.uid).is_some_and(|v| v.kind == Kind::Effect) {
                continue;
            }
            if let Some(event) = cue(event, index, def, floors, material) {
                ids.push(event.id);
                events.push(Trigger { event, index, spawned: Cell::new(None) })
            }
        }
        if let Some(rows) = rows {
            rows.effect_ids(cx, &mut ids)?
        }
        if ids.is_empty() {
            return Ok(None);
        }
        ids.sort_unstable();
        ids.dedup();
        let library = provider.load(cx, &scene.stage, &scene.assets, &ids)?;
        let mut player = library.clone().player(&scene.stage)?;
        player.configure(None, 20.);
        let mut magic = rows.map(|_| library.clone().player(&scene.stage)).transpose()?;
        if let Some(player) = &mut magic {
            player.configure(None, 20.);
        }
        Ok(Some(Self {
            library,
            player,
            magic,
            magic_count: 0,
            magic_stats: Stats::default(),
            count: events.len(),
            events,
            stats: Stats::default(),
        }))
    }

    pub fn current(&self, p: &Project, stage: &Stage) -> bool {
        self.library.is_current(p, stage)
    }

    pub fn draw(
        &mut self,
        current: &Prepared,
        pose: &Posed<'_>,
        clock: &Clock,
        magic: Option<&Magic>,
        view: &CameraView,
        states: bool,
    ) -> Result<()> {
        let Some(take) = current.take.as_ref() else { return Ok(()) };
        let triggers = self
            .events
            .iter()
            .filter_map(|tr| {
                let event = &take.events.0[tr.index];
                if states && !event.enabled(&clock.disabled) {
                    tr.spawned.set(None);
                    return None;
                }
                let visual = current.visuals.get(&event.uid)?;
                let anchor = pose.anchor(visual, tr.event.ignore_angle);
                Some((tr.event, move |t| tr.at(t, anchor)))
            })
            .collect::<Vec<_>>();
        let flights = magic
            .into_iter()
            .flat_map(Magic::shots)
            .map(|(shot, path, anchor, start)| {
                (shot, start, move |time: f32| shot.world_at(path, time - start) * anchor)
            })
            .collect::<Vec<_>>();
        let mut cues = Vec::with_capacity(triggers.len().max(flights.len()));
        for (e, world_at) in &triggers {
            cues.push(Cue { id: e.id, start: e.start, end: e.end, seed: e.seed, world_at });
        }
        self.count = cues.len();
        self.stats = self.player.frame(&cues, clock.time, view.position, view.forward)?;
        let Some(magic) = &mut self.magic else { return Ok(()) };
        cues.clear();
        for (shot, start, world_at) in &flights {
            cues.push(Cue {
                id: shot.id,
                start: start + shot.start,
                end: Some(start + shot.end),
                seed: (shot.seed ^ start.to_bits()) | 1,
                world_at,
            });
        }
        self.magic_count = cues.len();
        self.magic_stats = magic.frame(&cues, clock.time, view.position, view.forward)?;
        Ok(())
    }
}

#[test]
fn non_following_spawns_hold_until_replay() {
    let event =
        Effect { id: 1, dummy: 4, one_shot: true, ignore_angle: false, follows: false, start: 1., end: None, seed: 7 };
    let mut trigger = Trigger { event, index: 0, spawned: Cell::new(None) };
    let a = Matrix4x4::IDENTITY;
    let b = Matrix4x4::from_translation(sb_io::Vector3::UNIT_X);
    assert_eq!(trigger.at(1., Some(a)), a);
    assert_eq!(trigger.at(2., Some(b)), a);
    assert_eq!(trigger.at(1., Some(b)), b);
    assert_eq!(trigger.at(1.5, None), b);
    trigger.event.follows = true;
    assert_eq!(trigger.at(2., Some(a)), a);
}
