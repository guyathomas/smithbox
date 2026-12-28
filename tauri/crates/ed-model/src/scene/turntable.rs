//! Display-only rotation. The angles belong to the view, so another model starts at the same angles.
//! They are kept as entered rather than recovered from a quaternion at a gimbal lock.
use sb_contract::event::ViewChange;
use sb_contract::{AppError, DocId, Project, Registry, Result};
use sb_io::Quaternion;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::model_core::ModelViews;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
pub struct Turntable {
    pub angles: [f32; 3],
    pub spin: bool,
    pub speed: f32,
}

impl Default for Turntable {
    fn default() -> Self {
        Self { angles: [0.0; 3], spin: false, speed: 45.0 }
    }
}

impl Turntable {
    pub fn rotation(&self) -> Quaternion {
        let [x, y, z] = self.angles.map(f32::to_radians);
        Quaternion::from_yaw_pitch_roll(y, x, z)
    }

    pub fn running(&self) -> bool {
        self.spin && self.speed != 0.0
    }
}

fn wrap(degrees: f32) -> f32 {
    (degrees + 180.0).rem_euclid(360.0) - 180.0
}

#[derive(Debug, Deserialize, TS)]
struct TurnView {
    view: u32,
}

#[derive(Debug, Deserialize, TS)]
struct TurnModel {
    view: u32,
    /// Degrees around the X, Y and Z axes.
    angles: [f32; 3],
}

#[derive(Debug, Deserialize, TS)]
struct SetTurntable {
    view: u32,
    change: TurntableChange,
}

#[derive(Debug, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum TurntableChange {
    Axis { axis: u8, degrees: f32 },
    Quick { axis: u8 },
    Spin { on: bool },
    Speed { speed: f32 },
    Reset,
}

pub(super) fn register(r: &mut Registry) {
    r.query("model/viewport/turntable", state);
    r.edit("model/viewport/rotate", rotate);
    r.edit("model/viewport/set-turntable", change);
}

fn state(project: &Project, args: TurnView) -> Result<Turntable> {
    Ok(project.parts.get::<ModelViews>()?.get(args.view)?.turntable)
}

fn rotate(project: &mut Project, args: TurnModel) -> Result<()> {
    let mut value = state(project, TurnView { view: args.view })?;
    if !args.angles.iter().all(|angle| angle.is_finite()) {
        return Err(AppError::invalid("Invalid display angle"));
    }
    value.angles = args.angles.map(wrap);
    update(project, args.view, value)
}

fn change(project: &mut Project, args: SetTurntable) -> Result<()> {
    let mut value = state(project, TurnView { view: args.view })?;
    match args.change {
        TurntableChange::Axis { axis, degrees } if axis < 3 && degrees.is_finite() => {
            value.angles[axis as usize] = wrap(degrees)
        }
        TurntableChange::Quick { axis } if axis < 3 => {
            let angle = &mut value.angles[axis as usize];
            *angle = wrap(*angle + 90.0);
        }
        TurntableChange::Spin { on } => value.spin = on,
        TurntableChange::Speed { speed } if speed.is_finite() => value.speed = speed.clamp(-360.0, 360.0),
        TurntableChange::Reset => {
            value.angles = [0.0; 3];
            value.spin = false;
        }
        _ => return Err(AppError::invalid("Invalid turntable control")),
    }
    update(project, args.view, value)
}

fn update(project: &mut Project, view: u32, value: Turntable) -> Result<()> {
    project.parts.get_mut::<ModelViews>()?.get_mut(view)?.turntable = value;
    ModelViews::emit(project, view, ViewChange::Filter);
    Ok(())
}

/// Also used when a different document is shown. An empty view keeps the angles for the next model.
pub(super) fn attach(project: &mut Project, view: u32, seconds: f32) -> Result<(Option<DocId>, Turntable)> {
    let current = project.parts.get_mut::<ModelViews>()?.get_mut(view)?;
    let doc = current.model();
    let value = &mut current.turntable;
    if value.running() && seconds > 0.0 {
        value.angles[1] = wrap(value.angles[1] + value.speed * seconds);
    }
    let value = *value;

    Ok((doc, value))
}
