use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use ed_map::scene::rendering::Frame;
use sb_contract::Result;
use sb_io::Vector3;
use sb_render::debug_primitives::PrimitiveProxy;
use sb_render::presenter::Change;
use sb_render::viewport_host::{Surroundings, ViewportOwner};
use sb_settings::{FxEditorSettings, Settings, ViewportSettings};
use sb_viewport::{BoundingBox, ViewportCamera};

use super::debug::Markers;
use super::playback::{Host, Motion, Running, Tick};
use super::{FxStatus, Prepared, Scene};
use crate::display::{self, Display, Picture, Stats};

#[derive(PartialEq)]
struct Key {
    settings: display::Settings,
    motion: Motion,
    time: f32,
    revision: u64,
    particles: bool,
    lights: bool,
    highlight: bool,
    eye: Vector3,
    forward: Vector3,
}

impl Key {
    fn of(s: &FxEditorSettings, tick: &Tick, camera: &ViewportCamera, viewport: &ViewportSettings) -> Self {
        let view = camera.view(viewport);
        Self {
            settings: s.into(),
            motion: s.into(),
            time: tick.time,
            revision: tick.revision,
            particles: s.FxEditor_Viewport_Display_Particle_Markers,
            lights: s.FxEditor_Viewport_Display_Light_Markers,
            highlight: s.FxEditor_EffectTree_Highlight_Selected,
            eye: view.position,
            forward: view.forward,
        }
    }
}

#[derive(Default)]
struct Active {
    source: Weak<Prepared>,
    key: Option<Key>,
    running: Option<Running>,
    position: Option<Vector3>,
    display: Display,
    last: Option<Instant>,
    markers: Vec<PrimitiveProxy>,
    selection: Option<BoundingBox>,
    marked: usize,
}

impl Active {
    fn draw(
        &mut self,
        now: Instant,
        scene: &Scene,
        prepared: &Prepared,
        tick: &Tick,
        key: &mut Key,
        camera: &mut ViewportCamera,
    ) -> Result<FxStatus> {
        let library = &prepared.library;
        let definition = library.effect(prepared.effect).expect("prepared viewport effect");
        let mut host = Host { effects: &library.effects, motion: key.motion, values: &tick.values };
        let running = Running::sample(&mut self.running, definition, prepared.effect as u32, tick, key.eye, &mut host);
        let instance = &running.instance;
        let position = instance.world().translation();
        let settings = scene.stage.host.shared.get::<Settings>();
        if let Some(old) = self.position.replace(position) {
            if settings.fx_editor.FxEditor_Preview_Motion_Follow && settings.fx_editor.FxEditor_Preview_Motion != 0 {
                let delta = position - old;
                if delta.length_squared().is_finite() {
                    camera.transform.position += delta;
                    key.eye += delta;
                }
            }
        }
        let counts = &running.context.counts;
        let mut stats =
            Stats { active: 1, particles: counts.particles, missing: library.missing().len(), ..Default::default() };
        let hidden = |def: &_, id| std::ptr::eq(def, definition.as_ref()) && prepared.key.hidden.contains(&id);
        let picture = Picture {
            host: &host,
            stage: &scene.stage,
            library,
            settings: key.settings,
            eye: key.eye,
            forward: key.forward,
        };
        self.display.draw(picture, [instance], &hidden, &mut stats)?;
        if !tick.playing
            || self.last.is_none_or(|last| now.saturating_duration_since(last) >= Duration::from_millis(50))
        {
            let selected = prepared.key.selected.filter(|_| key.highlight);
            let lights = if key.lights { self.display.lights() } else { &[] };
            let markers = Markers::build(instance, &hidden, selected, key.particles, lights);
            self.selection = markers.selected;
            self.marked = markers.drawn;
            self.markers = markers.lines.draw(&scene.stage)?;
            self.last = Some(now);
        }
        Ok(FxStatus {
            state: instance.state(),
            finished: instance.is_finished(),
            terminated: instance.is_terminated(),
            nodes: counts.nodes,
            particles: counts.particles,
            volumes: running.context.forces.volumes.len(),
            cap: (counts.particle_cap_hits > 0 || counts.node_cap_hits > 0)
                .then_some((running.context.max_particles, running.context.max_nodes)),
            proxy_missing: counts.missing_proxies > 0 || counts.proxy_depth_hits > 0,
            markers: self.marked,
            selected: self.selection.is_some(),
            stats,
            ..Default::default()
        })
    }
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

impl ViewportOwner for Owner {
    type Target = ();
    fn surroundings(&self, _eye: Vector3, _settings: &ViewportSettings) -> Surroundings<'_> {
        Surroundings { lights: self.active.display.lights(), ..self.environment.surroundings() }
    }

    fn advance(&mut self, now: Instant, camera: &mut ViewportCamera, viewport: &ViewportSettings) -> Change {
        let scene = &self.scene;
        let lighting = self.environment.refresh(&scene.preview);
        let current = scene.current.read();
        let prepared = current.clone();
        let Some(prepared) = prepared else {
            if self.active.key.is_none() {
                return if lighting { Change::Still } else { Change::None };
            }
            self.active = Active::default();
            return Change::Still;
        };
        let settings = scene.stage.host.shared.get::<Settings>();
        let tick = scene.playback.lock().tick(now, &settings.fx_editor);
        drop(current);
        let mut key = Key::of(&settings.fx_editor, &tick, camera, viewport);
        let source = Arc::downgrade(&prepared);
        let active = &mut self.active;
        if !source.ptr_eq(&active.source) {
            active.source = source;
            active.last = None;
        } else if active.key.as_ref() == Some(&key) {
            return if lighting {
                Change::Still
            } else if tick.playing {
                Change::Moving
            } else {
                Change::None
            };
        }
        let result = active.draw(now, scene, &prepared, &tick, &mut key, camera);
        let current = scene.current.read();
        if !current.as_ref().is_some_and(|now| Arc::ptr_eq(now, &prepared)) {
            // A worker replaced the effect while its previous frame was in flight.
            return Change::Still;
        }
        let report = match result {
            Ok(report) => report,
            Err(e) => {
                active.display = Display::default();
                active.markers.clear();
                active.selection = None;
                scene.playback.lock().playing = false;
                FxStatus { error: Some(e.to_string()), ..Default::default() }
            }
        };
        active.key = Some(key);
        *scene.report.write() = (report, active.selection);
        if tick.playing {
            Change::Moving
        } else {
            Change::Still
        }
    }
}
