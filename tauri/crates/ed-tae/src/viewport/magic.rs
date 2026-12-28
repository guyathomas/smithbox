//! Cast positions are captured when the playhead passes a magic event.
//! Simulation runs away from both the GPU and project lock. Rewinding
//! discards stale jobs and replay captures the new, posed dummy.
use super::prepare::Prepared;
use crate::playback::{anchors::Posed, Clock};
use crate::tae_data::SimulationRole;
use ed_param::bank::ParamDoc;
use ed_projectile::{
    projectile_sim::{
        cast_bullets, child_bullets, flight_effect, format, hit_effect, run, AttackDefinition, BulletDefinition,
        ParamRow, ProjectileParams, SimulationResult, SimulationSettings,
    },
    viewport::{impacts, projectiles, shots, trails, wall, Shot},
};
use sb_contract::{AppError, DocId, Project, Result, TaskContext};
use sb_io::{Matrix4x4, Vector3 as V};
use sb_render::{
    debug_primitives::{BufferedLines, Lines},
    viewport_host::Stage,
};
use sb_settings::{settings::CastOrientation, Settings};
use std::{
    collections::{BTreeMap, HashSet},
    sync::{
        mpsc::{sync_channel, SyncSender, TrySendError},
        Arc, OnceLock, Weak,
    },
    thread,
    time::{Duration, Instant},
};

pub struct Rows {
    roots: Vec<i32>,
    bullets: ParamDoc,
    attacks: Vec<ParamDoc>,
}

impl Rows {
    pub fn of(project: &Project, id: i32, charged: bool) -> Option<Self> {
        if id < 0 {
            return None;
        }
        let params = ProjectileParams::of(project).ok()?;
        let roots = cast_bullets(ParamRow::with_id(params.spells()?, id)?, charged);
        let bullets = params.bullets_of_spells()?.clone();
        let attacks = params.attacks().cloned().collect();
        Some(Self { roots, bullets, attacks })
    }

    pub fn versions(&self) -> impl Iterator<Item = (DocId, u64)> + '_ {
        self.attacks.iter().chain([&self.bullets]).map(|d| (d.id, d.changes()))
    }

    fn effects(&self, row: i32) -> Option<(i32, i32)> {
        let row = ParamRow::with_id(&self.bullets, row)?;
        Some((flight_effect(row), hit_effect(row)))
    }

    // Prepare FX for secondary bullets too. A self-referential emitter
    // or repeating child doesn't require reading any row twice.
    pub fn effect_ids(&self, cx: &TaskContext, ids: &mut Vec<i32>) -> Result<()> {
        let mut visited = HashSet::new();
        let mut todo = self.roots.clone();
        while let Some(id) = todo.pop() {
            if !visited.insert(id) {
                continue;
            }
            cx.check()?;
            let Some(row) = ParamRow::with_id(&self.bullets, id) else { continue };
            ids.extend([flight_effect(row), hit_effect(row)].into_iter().filter(|n| *n > 0));
            todo.extend(child_bullets(row).into_iter().map(|p| p.1));
        }
        Ok(())
    }

    fn simulate(&self, settings: &SimulationSettings) -> Flight {
        let result = run(
            &self.roots,
            |id| {
                let row = ParamRow::with_id(&self.bullets, id)?;
                Some(BulletDefinition::of(row, |id| {
                    self.attacks.iter().find_map(|d| Some(AttackDefinition::of(ParamRow::with_id(d, id)?)))
                }))
            },
            settings,
        );
        let shots = shots(&result, true, true, |id| self.effects(id));
        Flight { result, shots }
    }
}

struct Flight {
    result: SimulationResult,
    shots: Vec<Shot>,
}
struct Job {
    settings: SimulationSettings,
    answer: Weak<OnceLock<Flight>>,
}

struct Cast {
    start: f32,
    anchor: Matrix4x4,
    settings: SimulationSettings,
    queued: bool,
    ready: Arc<OnceLock<Flight>>,
}

fn placement(mut root: Matrix4x4, point: Option<V>, fallback: f32) -> (Matrix4x4, f32) {
    let origin = root.translation();
    let point = point.unwrap_or(origin + V::UNIT_Y * fallback);
    root.set_translation(V::ZERO);
    let position = V::new(point.x, origin.y, point.z);
    let anchor = Matrix4x4::from_rotation_y(std::f32::consts::PI) * root * Matrix4x4::from_translation(position);
    (anchor, (point.y - origin.y).max(0.))
}

impl Cast {
    fn draw(&self, world: &mut Lines, time: f32) {
        let Some(flight) = self.ready.get() else { return };
        let time = time - self.start;
        let mut local = Lines::default();
        let result = &flight.result;
        trails(&mut local, result, time);
        projectiles(&mut local, result, time, true, true);
        impacts(&mut local, result, time);
        let s = &self.settings;
        if s.simulate_target {
            let target = local.batch(Lines::color(format::TARGET_COLOR, 1.));
            let p = s.target_position_at(time);
            target.push([p, V::new(p.x, 0., p.z)]);
            Lines::sphere(target, p, s.target_radius, 24);
        }
        if s.simulate_wall {
            wall(local.batch(Lines::color(format::WALL_COLOR, 1.)), s)
        }
        world.extend_transformed(local, &self.anchor)
    }
}

pub struct Magic {
    sender: SyncSender<Job>,
    settings: SimulationSettings,
    casts: BTreeMap<u32, Cast>,
    latest: Option<u32>,
    lines: BufferedLines,
    previous: Option<(Instant, f32)>,
    redraw: bool,
}

impl Magic {
    pub fn new(rows: Rows, settings: &Settings) -> Result<Option<Self>> {
        if rows.roots.is_empty() {
            return Ok(None);
        }
        let mut settings = SimulationSettings::of(&settings.projectile_editor);
        settings.orientation = CastOrientation::Forward;
        let (sender, receiver) = sync_channel::<Job>(8);
        thread::Builder::new()
            .name("Time Act spells".to_string())
            .spawn(move || {
                for job in receiver {
                    if job.answer.strong_count() == 0 {
                        continue;
                    }
                    let result = rows.simulate(&job.settings);
                    if let Some(answer) = job.answer.upgrade() {
                        let _ = answer.set(result);
                    }
                }
            })
            .map_err(|e| AppError::refused(e.to_string()))?;
        Ok(Some(Self {
            sender,
            settings,
            casts: BTreeMap::new(),
            latest: None,
            lines: BufferedLines::default(),
            previous: None,
            redraw: false,
        }))
    }

    pub fn latest(&self) -> Option<&SimulationResult> {
        self.casts.get(&self.latest?)?.ready.get().map(|f| &f.result)
    }

    pub fn shots(&self) -> impl Iterator<Item = (&Shot, &SimulationResult, Matrix4x4, f32)> {
        self.casts.values().filter_map(|c| Some((c, c.ready.get()?))).flat_map(|(cast, flight)| {
            flight.shots.iter().map(move |shot| (shot, &flight.result, cast.anchor, cast.start))
        })
    }

    pub fn update(
        &mut self,
        stage: &Stage,
        current: &Prepared,
        clock: &Clock,
        pose: &Posed<'_>,
        states: bool,
    ) -> Result<bool> {
        let Some(take) = current.take.as_ref() else { return Ok(false) };
        self.latest = None;
        let mut passed = HashSet::new();
        let mut loading = false;
        for event in &take.events.0 {
            if clock.time < event.start
                || event.simulation.role != SimulationRole::CastMagic
                || states && !event.enabled(&clock.disabled)
            {
                continue;
            }
            passed.insert(event.uid);
            let cast = self.casts.entry(event.uid).or_insert_with(|| {
                let point = current.visuals.get(&event.uid).and_then(|v| pose.anchor(v, true)).map(|m| m.translation());
                let (anchor, launch_height) = placement(pose.root(), point, self.settings.launch_height);
                let end = event.end.min(take.duration().max(event.start));
                let settings = SimulationSettings {
                    launch_height,
                    emitter_duration: (end - event.start).max(0.),
                    ..self.settings.clone()
                };
                Cast { start: event.start, anchor, settings, queued: false, ready: Arc::new(OnceLock::new()) }
            });
            if !cast.queued {
                let job = Job { settings: cast.settings.clone(), answer: Arc::downgrade(&cast.ready) };
                match self.sender.try_send(job) {
                    Ok(()) => cast.queued = true,
                    Err(TrySendError::Full(_)) => {}
                    Err(TrySendError::Disconnected(_)) => {
                        return Err(AppError::refused("The projectile worker stopped"))
                    }
                }
            }
            if cast.ready.get().is_some() {
                self.latest = Some(event.uid)
            } else {
                loading = true
            }
        }
        let removed = self.casts.len() != passed.len();
        self.casts.retain(|id, _| passed.contains(id));
        let updating = self.lines.update();
        self.redraw |= removed
            || self.previous.is_some_and(|(_, time)| time != clock.time)
            || self.previous.is_none() && !self.casts.is_empty();
        let draw = self.redraw
            && !self.lines.is_updating()
            && self.previous.is_none_or(|(when, _)| when.elapsed() >= Duration::from_millis(33));
        if draw {
            let mut lines = Lines::default();
            for cast in self.casts.values() {
                cast.draw(&mut lines, clock.time)
            }
            self.lines.show(stage, lines, true)?;
            self.previous = Some((Instant::now(), clock.time));
            self.redraw = false;
        }
        self.redraw |= loading;
        Ok(updating || self.redraw || draw)
    }
}

#[test]
fn magic_is_captured_at_the_dummy_and_flies_along_negative_z() {
    let root = Matrix4x4::from_translation(V::new(10., 2., 5.));
    let (anchor, height) = placement(root, Some(V::new(12., 4., 6.)), 1.);
    assert_eq!(height, 2.);
    assert_eq!(anchor.translation(), V::new(12., 2., 6.));
    assert!(anchor.m33 < -0.99);
    assert_eq!(placement(root, None, 1.5).1, 1.5);
    assert_eq!(placement(root, Some(V::ZERO), 1.).1, 0.);
}
