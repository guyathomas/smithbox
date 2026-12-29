//! The presenter keeps a consistent frame while new bakes and geometry load.
use std::{sync::Arc, time::Instant};

use super::{Frame, Renderer};
use crate::scene::lights;
use sb_io::Vector3;
use sb_render::{
    lighting::MapLightTable,
    presenter::Change,
    scene_pipeline::{Features, LightTables},
    viewport_host::{Surroundings, ViewportOwner},
};
use sb_settings::ViewportSettings;
use sb_viewport::ViewportCamera;

struct Owner<T> {
    // The editor lease contains only a weak reference to this state.
    _editor: Arc<T>,
    renderer: Arc<Renderer>,
    drawn: Arc<Frame>,
    table: Option<MapLightTable>,
}

impl Renderer {
    pub fn owner<T: Send + Sync + 'static>(self: &Arc<Self>, editor: Arc<T>) -> impl ViewportOwner {
        let table = MapLightTable::new(&self.stage.card.resources)
            .map_err(|_| tracing::warn!("No GPU memory for GPARAM preview lights"))
            .ok();
        Owner { _editor: editor, renderer: self.clone(), drawn: self.current(), table }
    }
}

impl<T: Send + Sync + 'static> ViewportOwner for Owner<T> {
    type Target = ();
    fn advance(&mut self, _now: Instant, _camera: &mut ViewportCamera, _settings: &ViewportSettings) -> Change {
        let frame = self.renderer.current();
        if Arc::ptr_eq(&frame, &self.drawn) {
            return Change::None;
        }
        let switched = !frame.same_map(&self.drawn);
        if switched {
            if let Some(previous) = &self.drawn.map {
                previous.geometry.show(false);
            }
        }
        if let Some(map) = &frame.map {
            if switched || !same_binding(&frame, &self.drawn) {
                map.bind(frame.environment.lightmaps.as_deref());
            }
            if switched {
                map.geometry.show(true);
            }
        }
        self.drawn = frame;
        Change::Still
    }

    fn capture_settings(&self, s: &mut ViewportSettings) {
        if let Some(game) = self.drawn.capture_game {
            s.Viewport_Render_Mode = i32::from(game);
        }
    }

    fn surroundings(&self, eye: Vector3, settings: &ViewportSettings) -> Surroundings<'_> {
        let game = self.renderer.stage.options.game;
        let env = &self.drawn.environment;
        let lighting = env.selected.as_ref().map(|l| &l.light);
        let lamps = self.drawn.map.as_ref().map_or(&[][..], |map| map.lamps.as_slice());
        let lights = self.table.as_ref().map(|table| {
            let (count, range) =
                lights::upload(table, lamps, eye, Features::new(settings, game, false), settings, lighting);
            *self.renderer.preview.lamp_counts.lock() = (count, range.count);
            range
        });
        Surroundings {
            lighting,
            tables: LightTables {
                lights,
                volumes: env.irradiance.as_ref().map(|v| v.tables()),
                lightmaps: env.lightmaps.as_ref().map_or(0, |maps| maps.start(game, settings, lighting)),
            },
            ..Default::default()
        }
    }
}

fn same_binding(a: &Frame, b: &Frame) -> bool {
    match (&a.environment.lightmaps, &b.environment.lightmaps) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}
