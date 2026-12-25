//! Where the animations of a cut are in the world: the keys of the `offset.sib` that each is under.
//!
//! Their rotations are in radians and turn about X first, then Z, then Y, as those of map parts do.

use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use sb_contract::Result;
use sb_io::{Matrix4x4, Quaternion, Vector3};
use sb_resources::animation_data::{Clip, SkeletonData};
use sb_scripts::mqb::Transform;

use super::content::{Content, Cut, Event};
use super::events::gone;
use super::resource_types::{ANIMATION, OFFSET};
use super::starter::is_player;

/// The placement of one animation resource in a cut.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    /// The id of the animation resource.
    pub animation: u32,
    /// The event of the `offset.sib`. Without one the animation is at the origin and can't be moved.
    pub offset: Option<u32>,
    /// In the order of their frames.
    pub(crate) keys: Vec<Transform>,
}

impl Placement {
    pub fn can_move(&self) -> bool {
        self.offset.is_some() && !self.keys.is_empty()
    }

    pub fn at(&self, frame: f32) -> Matrix4x4 {
        let next = self.keys.partition_point(|key| key.frame < frame);
        let (translation, rotation, scale) =
            match (next.checked_sub(1).map(|last| &self.keys[last]), self.keys.get(next)) {
                (Some(a), Some(b)) => {
                    let amount = (frame - a.frame) / (b.frame - a.frame);
                    let mix = |get: fn(&Transform) -> Vector3| get(a).lerp(get(b), amount);
                    (mix(|key| key.translation), mix(|key| key.rotation), mix(|key| key.scale))
                }
                (Some(only), None) | (None, Some(only)) => (only.translation, only.rotation, only.scale),
                (None, None) => return Matrix4x4::IDENTITY,
            };
        to_matrix(translation, rotation, scale)
    }
}

/// The angles are in radians. A scale of nothing is none.
pub fn to_matrix(translation: Vector3, angles: Vector3, scale: Vector3) -> Matrix4x4 {
    let turn = Quaternion::from_axis_angle;
    let y = turn(Vector3::UNIT_Y, angles.y);
    let rotation = y * turn(Vector3::UNIT_Z, angles.z) * turn(Vector3::UNIT_X, angles.x);
    let scale = if scale == Vector3::ZERO { Vector3::ONE } else { scale };
    Matrix4x4::from_scale(scale) * Matrix4x4::from_quaternion(rotation) * Matrix4x4::from_translation(translation)
}

/// The placements of the animations that a cut has events of, one for each.
pub fn placements(content: &Content, cut: &Cut) -> Vec<Placement> {
    let mut placements: Vec<Placement> = Vec::new();
    for timeline in &cut.timelines {
        let animations = timeline.events.iter().filter(|event| content.is_kind(event, ANIMATION));
        for animation in animations.filter_map(|event| event.resource.id()) {
            if placements.iter().any(|placement| placement.animation == animation) {
                continue;
            }
            let above = cut.parent_of(timeline);
            let offset = above.and_then(|above| above.events.iter().find(|event| content.is_kind(event, OFFSET)));
            let mut keys = offset.map_or_else(Vec::new, |offset| offset.data.transforms.clone());
            keys.sort_by(|a, b| a.frame.total_cmp(&b.frame));
            placements.push(Placement { animation, offset: offset.map(|offset| offset.id), keys });
        }
    }
    placements
}

/// Where the animation is that moves an actor or a camera.
pub fn root_of(placements: &[Placement], animation: Option<u32>, frame: f32) -> Matrix4x4 {
    let placement = placements.iter().find(|placement| Some(placement.animation) == animation);
    placement.map_or(Matrix4x4::IDENTITY, |placement| placement.at(frame))
}

/// Moves and turns every key of an `offset.sib` by the same, so that a placement that moves over the cut still does. The
/// angles are in radians.
pub fn shift(content: &mut Content, offset: u32, translation: Vector3, angles: Vector3) -> Result<()> {
    for key in &mut content.event_mut(offset).ok_or_else(gone)?.data.transforms {
        key.translation += translation;
        key.rotation += angles;
    }
    Ok(())
}

/// Where someone stands and which way they look, in degrees as map parts have it: the turn about +Y from +Z.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stand {
    pub position: Vector3,
    pub facing: f32,
}

/// The player of a cut: `c0000_0000`, with its first frame.
pub fn player<'a>(content: &'a Content, cut: &Cut) -> Option<(&'a Arc<super::content::Resource>, i32)> {
    let events: Vec<&Arc<Event>> = cut.events().collect();
    let of = |event: &&Arc<Event>| content.resource_of(event).is_some_and(|resource| is_player(resource));
    let first = events.iter().find(|event| of(event))?;
    let player = content.resource_of(first)?;
    let own = events.iter().filter(|event| event.resource == first.resource);
    Some((player, own.map(|event| event.data.start_frame).min().unwrap_or(0)))
}

/// Where the root of a skeleton is in its cut at a frame.
pub fn root_world(skeleton: &SkeletonData, clip: Option<&Clip>, frame: f32) -> Matrix4x4 {
    let last = clip.map_or(0, |clip| clip.frame_count.saturating_sub(1)) as f32;
    let moved = clip.and_then(|clip| Some(clip.sample(clip.track_of(0)?, frame.clamp(0.0, last))));
    let still = || skeleton.bones.first().map(|bone| bone.reference_pose);
    moved.or_else(still).map_or(Matrix4x4::IDENTITY, |bone| bone.scale_matrix() * bone.matrix())
}

/// How something at a place in the world stands.
pub fn stand(world: &Matrix4x4) -> Stand {
    Stand { position: world.translation(), facing: facing_of(world) }
}

/// Which way the +Z of a matrix goes on the ground, in degrees.
pub fn facing_of(world: &Matrix4x4) -> f32 {
    let forward = Vector3::UNIT_Z.transform_normal(world);
    if forward.x.abs() + forward.z.abs() < 1e-6 {
        0.0
    } else {
        forward.x.atan2(forward.z) * (180.0 / PI)
    }
}

/// Moves a whole cut so that what stands at `from` stands at `to`. `false` when no animation of it can be moved. Those at the
/// origin without an `offset.sib` stay there.
pub fn move_cut(content: &mut Content, cut: u32, from: Stand, to: Stand) -> Result<bool> {
    let placements = placements(content, content.cut(cut).ok_or_else(gone)?);
    let turn = normalize_degrees(to.facing - from.facing) * (PI / 180.0);
    let rotate = to_matrix(Vector3::ZERO, Vector3::new(0.0, turn, 0.0), Vector3::ONE);
    let mut moved = Vec::new();
    for placement in placements.iter().filter(|placement| placement.can_move()) {
        let Some(offset) = placement.offset.filter(|offset| !moved.contains(offset)) else { continue };
        moved.push(offset);
        // By the same whole turns for all keys, so that the cut still turns the short way from one to the next
        let first = placement.keys[0].rotation.y + turn;
        let wrap = wrap_radians(first) - first;
        for key in &mut content.event_mut(offset).ok_or_else(gone)?.data.transforms {
            key.translation = (key.translation - from.position).transform(&rotate) + to.position;
            key.rotation.y = key.rotation.y + turn + wrap;
        }
    }
    Ok(!moved.is_empty())
}

/// The same angle within -π and π.
pub fn wrap_radians(angle: f32) -> f32 {
    wrap(angle, TAU, PI)
}

/// The same angle within -180 and 180.
pub fn normalize_degrees(angle: f32) -> f32 {
    wrap(angle, 360.0, 180.0)
}

fn wrap(angle: f32, turn: f32, half: f32) -> f32 {
    let angle = angle % turn;
    if angle > half {
        angle - turn
    } else if angle < -half {
        angle + turn
    } else {
        angle
    }
}
