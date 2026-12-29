//! EDGE markers follow the displayed model. The tool captures clicks only
//! in an editable mode; a closed panel still draws the saved sidecar.
mod collision;
mod drawing;
mod input;
mod surface;
use super::Scene;
use crate::edge::{self, Mode, Session, Stamp};
pub(super) use collision::map_collision;
pub(super) use input::Frame;
use sb_io::{Matrix4x4, Quaternion, Vector3};
use sb_mapfiles::{
    edge::Edge,
    edge_edit::{self as edit, Handle},
};
use sb_settings::Settings;
use std::sync::Arc;
pub(super) use surface::Surface;

#[derive(Default, Clone)]
pub(super) struct Source {
    pub session: Option<Arc<Session>>,
    pub edge: Option<Arc<Edge>>,
    pub space: Matrix4x4,
    /// Only read-only map EDGE files own a high collision drawable.
    pub map_object: Option<u32>,
    pub hidden: bool,
}
impl Source {
    pub fn world(&self, display: Matrix4x4) -> Matrix4x4 {
        self.space * display
    }

    pub fn editing(&self) -> bool {
        !self.hidden && self.session.as_ref().is_some_and(|s| s.mode != Mode::Off)
    }
}

struct Context {
    source: Source,
    world: Matrix4x4,
    surface: Option<Arc<Surface>>,
}

impl Context {
    fn of(scene: &Scene) -> Self {
        let drawn = scene.drawn.read();
        let display = Matrix4x4::from_quaternion(drawn.display.unwrap_or(Quaternion::IDENTITY));
        Self { source: drawn.edge.clone(), world: drawn.edge.world(display), surface: drawn.edge_surface.clone() }
    }
    fn visible(&self, settings: &Settings) -> bool {
        !self.source.hidden && settings.model_editor.ModelEditor_DisplayEdgePoints
    }
    fn session(&self) -> Option<&Session> {
        self.source.session.as_deref()
    }
    fn picked(&self, handles: &[Handle]) -> Option<Vector3> {
        let (kind, point) = self.session()?.picked?;
        let local = edit::find(handles, kind, point)?.position;
        Some(local.transform(&self.world))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_viewport::Ray;

    #[test]
    fn edge_space_is_applied_before_the_turntable_and_reversed_for_picking() {
        let turn = Matrix4x4::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let point = Vector3::new(2., 3., 4.);
        let unplaced = Source::default();
        assert!(point.transform(&unplaced.world(turn)).distance(Vector3::new(4., 3., -2.)) < 1e-5);
        let placed = Source { space: Matrix4x4::from_translation(Vector3::new(10., -5., 1.)), ..unplaced };
        let world = placed.world(turn);
        let marker = Vector3::new(5., -2., -12.);
        assert!(point.transform(&world).distance(marker) < 1e-5);
        let hit = Ray::new(marker - Vector3::UNIT_X, Vector3::UNIT_X).transform(&world.invert().unwrap());
        assert!(hit.origin.distance(point - Vector3::UNIT_Z) < 1e-5);
        assert!(hit.direction.distance(Vector3::UNIT_Z) < 1e-5);
    }
}
