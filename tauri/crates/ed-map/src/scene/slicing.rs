//! AC6's flight volumes are in a separate archive and use the NVVA
//! transforms. Cutting them changes the shader input, not the mesh.
use super::{tools, Scene};
use crate::session::{Entity, EntityData, FileKind, OpenMap};
use sb_contract::{AppError, Project, ProjectType, Registry, Result};
use sb_render::scene_pipeline::NavVolumeSlice;
use sb_settings::RenderFilter;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub(super) fn register(r: &mut Registry) {
    r.query("map/viewport/volume", status);
    r.edit("map/viewport/slice", change);
}

pub(super) fn in_volume(map: &OpenMap, entity: &Entity) -> bool {
    let EntityData::Inside { of, .. } = entity.data() else { return false };
    map.files().iter().any(|f| f.kind == FileKind::NVVA && f.node == Some(*of))
}

#[derive(Clone, Copy, Serialize, TS)]
pub(super) struct Plane {
    enabled: bool,
    height: f32,
    cross: bool,
}
impl Default for Plane {
    fn default() -> Self {
        Self { enabled: false, height: 0., cross: true }
    }
}
impl Plane {
    pub fn uniform(&self) -> NavVolumeSlice {
        NavVolumeSlice {
            height: self.height,
            flags: if self.enabled {
                if self.cross {
                    3
                } else {
                    1
                }
            } else {
                0
            },
        }
    }
    fn apply(&mut self, action: Action, range: Option<(f32, f32)>, camera: f32) -> Result<()> {
        match action {
            Action::Enabled(true) => {
                if let Some((min, max)) = range {
                    if self.height < min || self.height > max {
                        self.height = min.midpoint(max);
                    }
                }
                self.enabled = true;
            }
            Action::Enabled(false) => self.enabled = false,
            Action::Cross(cross) => self.cross = cross,
            Action::Height(n) if n.is_finite() => self.height = n,
            Action::Camera if camera.is_finite() => self.height = camera,
            _ => return Err(AppError::invalid("Choose a finite height")),
        }
        Ok(())
    }
}

#[derive(Serialize, TS)]
struct Volume {
    plane: Plane,
    range: Option<(f32, f32)>,
}

fn range(scene: &Scene) -> Option<(f32, f32)> {
    let drawn = scene.drawn.read();
    drawn
        .objects
        .values()
        .filter(|entry| entry.item.filter == RenderFilter::NavVolume)
        .filter_map(|entry| entry.local_bounds().and_then(|_| entry.bounds()))
        .map(|b| (b.min.y, b.max.y))
        .filter(|(a, b)| a.is_finite() && b.is_finite() && b > a)
        .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
}

fn status(project: &Project, view: u32) -> Result<Option<Volume>> {
    let Ok(scene) = tools::scene(project, view) else { return Ok(None) };
    if scene.stage.options.game != ProjectType::AC6 {
        return Ok(None);
    }
    let plane = *scene.slice.read();
    Ok(Some(Volume { plane, range: range(&scene) }))
}

#[derive(Deserialize, TS)]
struct Slice {
    view: u32,
    action: Action,
}
#[derive(Deserialize, TS)]
enum Action {
    Enabled(bool),
    Height(f32),
    Cross(bool),
    Camera,
}

fn change(project: &mut Project, args: Slice) -> Result<()> {
    let scene = tools::scene(project, args.view)?;
    if scene.stage.options.game != ProjectType::AC6 {
        return Err(AppError::unsupported("Flight volumes require an Armored Core VI map"));
    }
    let bounds = if matches!(args.action, Action::Enabled(true)) { range(&scene) } else { None };
    let y = scene.stage.viewport.camera().transform.position.y;
    scene.slice.write().apply(args.action, bounds, y)?;
    scene.stage.viewport.changed();
    Ok(())
}

#[test]
fn enable_uses_the_loaded_height_range_only_when_the_old_value_is_outside() {
    let mut p = Plane::default();
    assert_eq!(p.uniform().flags, 0);
    p.apply(Action::Enabled(true), Some((10., 50.)), 80.).unwrap();
    assert_eq!(p.uniform(), NavVolumeSlice { height: 30., flags: 3 });
    p.apply(Action::Height(22.), None, 80.).unwrap();
    p.apply(Action::Cross(false), None, 80.).unwrap();
    p.apply(Action::Enabled(false), None, 80.).unwrap();
    p.apply(Action::Enabled(true), Some((10., 50.)), 80.).unwrap();
    assert_eq!(p.uniform(), NavVolumeSlice { height: 22., flags: 1 });
    p.apply(Action::Camera, None, 80.).unwrap();
    assert!(p.apply(Action::Height(f32::NAN), None, 0.).is_err());
    assert_eq!(p.height, 80.);
}
