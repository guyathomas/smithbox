use sb_contract::Result;
use sb_io::Vector3;
use sb_maps::query_core::RandomSource;
use sb_settings::settings::RandomiseRotationDirection as Axis;
use sb_settings::Settings;

use super::loose::Loose;
use crate::entities::{own_transform, transform_values, turned_by, Transform};

/// Turns each copy by a random angle (`MapEditorActionHelper.RandomiseRotation`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RandomTurn {
    pub axis: Axis,
    /// In degrees. The angles go from 0 up to it.
    pub range: f32,
}

impl RandomTurn {
    /// `None` when the user didn't turn it on.
    pub fn from_settings(settings: &Settings) -> Option<Self> {
        let settings = &settings.map_editor;
        settings.Toolbar_Duplicate_Randomise_Rotation.then_some(Self {
            axis: settings.Toolbar_Duplicate_Randomise_Rotation_Dir,
            range: settings.Toolbar_Duplicate_Randomise_Rotation_Range,
        })
    }

    pub(super) fn apply(&self, object: &mut Loose, random: &mut dyn RandomSource) -> Result<()> {
        let angle = random.next_f64() as f32 * self.range;
        let turn = match self.axis {
            Axis::X => Vector3::new(angle, 0.0, 0.0),
            Axis::Y => Vector3::new(0.0, angle, 0.0),
            Axis::Z => Vector3::new(0.0, 0.0, angle),
            _ => return Ok(()),
        };
        if let Some((path, value)) = turned_by(object.get(), turn) {
            path.set(object.get_mut()?, value)?;
        }
        Ok(())
    }
}

/// Moves, turns and scales objects at random (`ScrambleAction`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Scramble {
    /// What is added to X, Y and Z. `None` leaves one as it is.
    pub position: [Option<Spread>; 3],
    /// In degrees.
    pub rotation: [Option<Spread>; 3],
    /// What the scale becomes, whatever it was.
    pub scale: [Option<Spread>; 3],
    /// All three directions get the scale of X, from these numbers even if X itself stays.
    pub same_scale: Option<Spread>,
}

/// Any number from one up to, but not including, another. The first can be the greater one.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Spread {
    pub from: f32,
    pub to: f32,
}

impl Spread {
    fn pick(self, random: &mut dyn RandomSource) -> f32 {
        let (from, to) = (f64::from(self.from), f64::from(self.to));
        (random.next_f64() * (to - from) + from) as f32
    }
}

impl Scramble {
    pub fn from_settings(settings: &Settings) -> Self {
        let settings = &settings.map_editor;
        let spread = |is_on: bool, from: f32, to: f32| is_on.then_some(Spread { from, to });
        macro_rules! spreads {
            ($($is_on:ident $from:ident $to:ident)*) => {
                [$(spread(settings.$is_on, settings.$from, settings.$to)),*]
            };
        }
        let of_x = Spread { from: settings.Scrambler_OffsetMin_Scale_X, to: settings.Scrambler_OffsetMax_Scale_X };
        Self {
            position: spreads![
                Scrambler_RandomisePosition_X Scrambler_OffsetMin_Position_X Scrambler_OffsetMax_Position_X
                Scrambler_RandomisePosition_Y Scrambler_OffsetMin_Position_Y Scrambler_OffsetMax_Position_Y
                Scrambler_RandomisePosition_Z Scrambler_OffsetMin_Position_Z Scrambler_OffsetMax_Position_Z
            ],
            rotation: spreads![
                Scrambler_RandomiseRotation_X Scrambler_OffsetMin_Rotation_X Scrambler_OffsetMax_Rotation_X
                Scrambler_RandomiseRotation_Y Scrambler_OffsetMin_Rotation_Y Scrambler_OffsetMax_Rotation_Y
                Scrambler_RandomiseRotation_Z Scrambler_OffsetMin_Rotation_Z Scrambler_OffsetMax_Rotation_Z
            ],
            scale: spreads![
                Scrambler_RandomiseScale_X Scrambler_OffsetMin_Scale_X Scrambler_OffsetMax_Scale_X
                Scrambler_RandomiseScale_Y Scrambler_OffsetMin_Scale_Y Scrambler_OffsetMax_Scale_Y
                Scrambler_RandomiseScale_Z Scrambler_OffsetMin_Scale_Z Scrambler_OffsetMax_Scale_Z
            ],
            same_scale: settings.Scrambler_RandomiseScale_SharedScale.then_some(of_x),
        }
    }

    /// Where something goes that was here (`GetScrambledTransform`). What is off takes no number from `random`.
    pub fn apply(&self, from: &Transform, random: &mut dyn RandomSource) -> Transform {
        let mut pick = |spreads: [Option<Spread>; 3]| spreads.map(|spread| spread.map(|spread| spread.pick(random)));
        let (position, rotation, mut scale) = (pick(self.position), pick(self.rotation), pick(self.scale));
        if let Some(shared) = self.same_scale {
            let same = scale[0].unwrap_or_else(|| shared.pick(random));
            scale = scale.map(|scale| scale.map(|_| same));
        }
        let mut to = *from;
        to.position = plus(from.position, position);
        if rotation.iter().any(Option::is_some) {
            const RADIANS: f32 = std::f32::consts::PI / 180.0;
            let angles = rotation.map(|angle| angle.map(|angle| RADIANS * angle));
            to.rotation = Transform::new(Vector3::ZERO, plus(from.euler(), angles)).rotation;
        }
        let old = from.scale;
        to.scale = Vector3::new(scale[0].unwrap_or(old.x), scale[1].unwrap_or(old.y), scale[2].unwrap_or(old.z));
        to
    }

    /// Does nothing to what has no place.
    pub(super) fn apply_to(&self, object: &mut Loose, random: &mut dyn RandomSource) -> Result<()> {
        let to = self.apply(&own_transform(object.get()), random);
        for (path, value) in transform_values(object.get(), &to, true) {
            path.set(object.get_mut()?, value)?;
        }
        Ok(())
    }
}

/// Without a number the old one stays exactly.
fn plus(vector: Vector3, offsets: [Option<f32>; 3]) -> Vector3 {
    let add = |old: f32, offset: Option<f32>| offset.map_or(old, |offset| old + offset);
    Vector3::new(add(vector.x, offsets[0]), add(vector.y, offsets[1]), add(vector.z, offsets[2]))
}
