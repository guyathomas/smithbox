use std::{
    sync::{Arc, Weak},
    time::{Duration, Instant},
};

use ed_map::scene::rendering::Frame;
use sb_contract::{
    event::{ViewChange, ViewChanged},
    Event, Result,
};
use sb_io::Vector3;
use sb_render::{
    debug_primitives::BufferedLines,
    fx::effects::{Player, Stats},
    presenter::Change,
    viewport_host::{Surroundings, ViewportOwner},
};
use sb_settings::{Localization, Settings, ViewportSettings};
use sb_viewport::{CameraView, ViewportCamera};

use super::{
    effects,
    geometry::{Bullets, Scenery},
    overlay, Prepared, ProjectileStatus, Scene, EDITOR,
};
use crate::projectile_sim::{Playback, SimulationSettings};

const INTERVAL: Duration = Duration::from_millis(33);

#[derive(Default)]
struct Active {
    source: Weak<Prepared>,
    player: Option<Box<dyn Player>>,
    scenery: BufferedLines,
    bullets: BufferedLines,
    scenery_for: Option<(SimulationSettings, Scenery)>,
    bullets_for: Option<(SimulationSettings, Bullets, u32, f32)>,
    clock: Option<Instant>,
    last: Option<Instant>,
}

pub(super) struct Owner {
    scene: Arc<Scene>,
    active: Active,
    environment: Frame,
}

impl Owner {
    pub fn new(scene: Arc<Scene>) -> Self {
        Self { scene, active: Active::default(), environment: Frame::default() }
    }
}

struct Input<'a> {
    now: Instant,
    scene: &'a Scene,
    prepared: &'a Prepared,
    settings: &'a Settings,
    view: CameraView,
    playback: &'a Playback,
}

impl Active {
    fn draw(&mut self, input: Input<'_>) -> Result<(ProjectileStatus, bool)> {
        let Input { scene, prepared, settings, view, playback, now } = input;
        let s = &settings.projectile_editor;
        let stage = &scene.stage;
        let setup = SimulationSettings::of(s);
        let scenery = (setup.clone(), Scenery::from(s));
        let result = playback.result.as_deref();
        let time = playback.time;
        let mut changed = false;
        let mut waiting = false;
        if self.scenery_for.as_ref() != Some(&scenery) {
            if self.scenery.is_updating() {
                waiting = true;
            } else {
                self.scenery.show(stage, scenery.1.lines(&setup), false)?;
                self.scenery_for = Some(scenery);
                changed = true;
            }
        }
        let bullets = (setup.clone(), Bullets::from(s), playback.simulation, time);
        if self.bullets_for.as_ref() != Some(&bullets) {
            if self.bullets.is_updating()
                || self.last.is_some_and(|last| now.saturating_duration_since(last) < INTERVAL)
            {
                waiting = true;
            } else {
                self.bullets.show(stage, bullets.1.lines(&setup, result, time), false)?;
                self.bullets_for = Some(bullets);
                self.last = Some(now);
                changed = true;
            }
        }
        if changed {
            stage.card.resources.geometry.flush();
        }
        let rebuilding = self.scenery.update() | self.bullets.update();
        let mut stats = Stats::default();
        let mut damage = None;
        if let Some(result) = result {
            if let Some(player) = &mut self.player {
                stats = effects::draw(&mut **player, result, &prepared.shots, time, &view)?;
            }
            if s.ProjectileEditor_Display_Damage {
                let words = stage.host.shared.get::<Localization>();
                damage = overlay::project(stage.options.game, &words, &setup, result, time, &view);
            }
        }
        Ok((
            ProjectileStatus {
                simulation: playback.simulation,
                time,
                playing: playback.playing,
                stats,
                damage,
                error: None,
            },
            rebuilding || waiting || changed,
        ))
    }
}

impl ViewportOwner for Owner {
    type Target = ();

    fn surroundings(&self, _eye: Vector3, _settings: &ViewportSettings) -> Surroundings<'_> {
        let lights = self.active.player.as_ref().map_or(&[][..], |p| p.lights());
        Surroundings { lights, ..self.environment.surroundings() }
    }

    fn advance(&mut self, now: Instant, camera: &mut ViewportCamera, viewport: &ViewportSettings) -> Change {
        let scene = &self.scene;
        let environment = self.environment.refresh(&scene.preview);
        let active = &mut self.active;
        let Some(prepared) = scene.current.read().clone() else { return Change::None };
        let settings = scene.stage.host.shared.get::<Settings>();
        let new = !active.source.ptr_eq(&Arc::downgrade(&prepared));
        if new {
            active.source = Arc::downgrade(&prepared);
            active.clock = None;
            active.last = None;
            active.player = None;
            if let Some(library) = &prepared.library {
                match library.clone().player(&scene.stage) {
                    Ok(p) => active.player = Some(p),
                    Err(error) => {
                        scene.report.write().error = Some(error.message);
                        return Change::Still;
                    }
                }
            }
        }
        let prior = active.clock.replace(now);
        let seconds = if scene.loading.is_locked() {
            0.
        } else {
            prior.map_or(0., |t| now.saturating_duration_since(t).as_secs_f32().min(0.25))
        };
        let Some((playback, finished)) =
            scene.simulator.frame(prepared.key.simulation, &settings.projectile_editor, seconds)
        else {
            active.clock = None;
            return Change::None;
        };
        if finished {
            scene.stage.host.emit(Event::ViewChanged(ViewChanged {
                project: scene.project,
                editor: EDITOR.to_owned(),
                view: 0,
                change: ViewChange::Active,
            }));
        }
        if !playback.playing {
            active.clock = None;
        }
        let input = Input {
            now,
            scene,
            prepared: &prepared,
            settings: &settings,
            view: camera.view(viewport),
            playback: &playback,
        };
        let result = active.draw(input);
        let held = scene.current.read();
        if !held.as_ref().is_some_and(|p| Arc::ptr_eq(p, &prepared)) {
            return Change::Still;
        }
        let (report, drawing) = match result {
            Ok(value) => value,
            Err(error) => (
                ProjectileStatus {
                    error: Some(error.message),
                    time: playback.time,
                    simulation: playback.simulation,
                    ..Default::default()
                },
                false,
            ),
        };
        *scene.report.write() = report;
        if playback.playing || drawing {
            Change::Moving
        } else if new || environment || finished {
            Change::Still
        } else {
            Change::None
        }
    }
}
