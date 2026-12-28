//! Drags preview on the render thread. Release queues an edit for the
//! scene worker, where re-encoding an HKT cannot stall drawing. The lease,
//! selected cut and exact content are checked again before a single commit.
use super::{
    cameras::{self, Shot},
    snapshot::{Key, Script},
};
use crate::{
    core::{
        actors::{change_havok, move_in_havok},
        bank::{self, CutsceneBank},
        camera::{Axes, CameraKeys},
        placement::{self, Placement},
        Content,
    },
    ui::CutsceneViews,
};
use sb_contract::{AppError, Project, Result, TaskContext};
use sb_io::{Matrix4x4, Vector3};
use sb_render::presenter::ViewportId;
use sb_settings::{GizmosMode, Settings};
use sb_viewport::{Drag, GizmoTarget, Transform, ViewportCamera};
use std::{borrow::Cow, sync::Arc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Selection {
    Placement(u32),
    Camera(u32, i32),
    Actor(u32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Target {
    pub ticket: u32,
    pub selection: Selection,
    at: f32,
}

impl Selection {
    pub fn of(p: &Project, view: u32) -> Option<Self> {
        let bank = p.parts.get::<CutsceneBank>().ok()?;
        let shown = p.parts.get::<CutsceneViews>().ok()?.get(view).ok()?.shown(bank)?;
        if let Some(id) = shown.placement() {
            return Some(Self::Placement(id));
        }
        let resource = shown.event()?.resource.id()?;
        Some(shown.key().map_or(Self::Actor(resource), |at| Self::Camera(resource, at)))
    }
    pub fn target(
        self,
        script: &Script,
        ticket: u32,
        at: f32,
        through: bool,
        settings: &Settings,
    ) -> Option<GizmoTarget<Target>> {
        let place = match self {
            Self::Placement(id) => {
                let p = script.placements.iter().find(|p| p.animation == id && p.can_move())?;
                let first = p.keys.first()?;
                Transform::from_euler(first.translation, first.rotation)
            }
            Self::Camera(id, frame) if !through => {
                let shot = script.cameras.iter().find(|c| c.id == id && c.key_id.is_some())?;
                shot.keyed()?.keys().iter().find(|k| k.frame == frame)?;
                shot.transform(&script.placements, frame as f32, settings)
            }
            Self::Actor(id) if !through => {
                let role = script.roles.iter().find(|r| r.id == id)?;
                role.track.as_ref()?.clip.as_ref()?;
                role.animation?;
                let root = role.root(at, role.cut_root(&script.placements, at)).decompose();
                Transform::new(root.translation, root.rotation?.normalize(), Vector3::ONE)
            }
            _ => return None,
        };
        Some(GizmoTarget { what: Target { ticket, selection: self, at }, place, can_be_scaled: false })
    }
}

#[derive(Clone)]
pub(super) enum Motion {
    Actor { id: u32, name: String, animation: u32, delta: Matrix4x4 },
    Placement { offset: u32, shift: Vector3, turn: Vector3 },
    Camera { id: u32, name: String, keys: Arc<CameraKeys> },
}

fn actor_delta(drag: &Drag<Target>, root: Matrix4x4) -> Option<Matrix4x4> {
    let translate = Matrix4x4::from_translation;
    let rotation = Matrix4x4::from_quaternion;
    let world = if drag.mode == GizmosMode::Rotate {
        let pivot = drag.from.position;
        translate(-pivot)
            * rotation(drag.from.rotation.normalize().inverse())
            * rotation(drag.to.rotation.normalize())
            * translate(pivot)
    } else {
        translate(drag.to.position - drag.from.position)
    };
    let delta = root * world * root.invert()?;
    let parts = delta.decompose();
    let turn = parts.rotation?;
    let length = parts.translation.length();
    if !turn.length_squared().is_finite() || !length.is_finite() || (length < 1e-5 && (turn.w.abs() - 1.).abs() < 1e-6)
    {
        return None;
    }
    Some(delta)
}

fn camera_keys(
    c: &Shot,
    frame: i32,
    drag: &Drag<Target>,
    placements: &[Placement],
    settings: &Settings,
) -> Option<Arc<CameraKeys>> {
    let keys = c.keyed()?;
    let mut all = keys.keys().to_vec();
    let key = all.iter_mut().find(|k| k.frame == frame)?;
    let mut pose = c.pose(frame as f32, settings)?;
    let root = c.root(placements, frame as f32);
    let mut camera = ViewportCamera::new(Default::default(), &settings.viewport);
    camera.transform = drag.to;
    let local = cameras::local(&camera, root, settings)?;
    let rotating = drag.mode == GizmosMode::Rotate;
    if rotating {
        pose.bone.rotation = local.bone.rotation
    } else {
        pose.bone.translation = local.bone.translation
    }
    let made =
        keys.key_for(frame, pose, c.base_pose(frame as f32, settings)?, Some(key), &Axes::from_settings(settings));
    if rotating {
        key.values.rotation = made.values.rotation
    } else {
        key.values.position = made.values.position
    }
    if keys.keys() == all {
        return None;
    }
    let mut keys = keys.clone();
    keys.set_keys(all);
    Some(Arc::new(keys))
}

impl Motion {
    pub fn from_drag(script: &Script, drag: &Drag<Target>, settings: &Settings) -> Option<Self> {
        if drag.from == drag.to {
            return None;
        }
        let at = drag.what.at;
        Some(match drag.what.selection {
            Selection::Placement(id) => {
                let offset = script.placements.iter().find(|p| p.animation == id)?.offset?;
                let (shift, turn) = if drag.mode == GizmosMode::Rotate {
                    (Vector3::ZERO, drag.to.euler() - drag.from.euler())
                } else {
                    (drag.to.position - drag.from.position, Vector3::ZERO)
                };
                if !shift.length_squared().is_finite() || !turn.length_squared().is_finite() {
                    return None;
                }
                Self::Placement { offset, shift, turn }
            }
            Selection::Actor(id) => {
                let role = script.roles.iter().find(|r| r.id == id)?;
                Self::Actor {
                    id,
                    name: role.name.clone(),
                    animation: role.animation?,
                    delta: actor_delta(drag, role.cut_root(&script.placements, at))?,
                }
            }
            Selection::Camera(id, frame) => {
                let c = script.cameras.iter().find(|c| c.id == id)?;
                Self::Camera {
                    id,
                    name: c.key_id.clone()?,
                    keys: camera_keys(c, frame, drag, &script.placements, settings)?,
                }
            }
        })
    }
    pub fn placements<'a>(motion: Option<&Self>, source: &'a [Placement]) -> Cow<'a, [Placement]> {
        let Some(Self::Placement { offset, shift, turn }) = motion else { return Cow::Borrowed(source) };
        let mut placed = source.to_vec();
        for p in placed.iter_mut().filter(|p| p.offset == Some(*offset)) {
            for k in &mut p.keys {
                k.translation += *shift;
                k.rotation += *turn
            }
        }
        Cow::Owned(placed)
    }
    pub fn camera<'a>(motion: Option<&Self>, shot: &'a Shot) -> Cow<'a, Shot> {
        if let Some(Self::Camera { id, keys, .. }) = motion {
            if *id == shot.id {
                let mut copy = shot.clone();
                copy.keys = Some(keys.clone());
                return Cow::Owned(copy);
            }
        }
        Cow::Borrowed(shot)
    }
    pub fn actor(motion: Option<&Self>, resource: u32) -> Matrix4x4 {
        if let Some(Self::Actor { id, delta, .. }) = motion {
            if resource == *id {
                return *delta;
            }
        }
        Matrix4x4::IDENTITY
    }
    fn change(&self, cx: &TaskContext, content: &mut Content) -> Result<&'static str> {
        match self {
            Self::Placement { offset, shift, turn } => {
                placement::shift(content, *offset, *shift, *turn)?;
                Ok("CUTSCENE_Properties_Move")
            }
            Self::Camera { name, keys, .. } => {
                Arc::make_mut(&mut content.cameras).set(name, Some(keys.clone()));
                Ok("CUTSCENE_Keys_Frame")
            }
            Self::Actor { name, animation, delta, .. } => {
                let reader = cx.read(bank::animation_reader)?;
                let first = std::cell::Cell::new(true);
                change_havok(content, *animation, |bytes| {
                    cx.check()?;
                    // A newly added actor can be absent from the base recorded
                    // for camera key edits. Leave that copy untouched.
                    if !first.replace(false)
                        && !reader.scene(bytes, None)?.iter().any(|t| t.skeleton.name.eq_ignore_ascii_case(name))
                    {
                        return Ok(bytes.to_vec());
                    }
                    Ok(move_in_havok(&reader, bytes, name, delta)?.0)
                })?;
                Ok("CUTSCENE_Actor_Move_Header")
            }
        }
    }
}

pub(super) struct Pending {
    pub key: Key,
    pub motion: Motion,
    pub selected: Selection,
}
impl Pending {
    pub fn finish(self, cx: &TaskContext, viewport: ViewportId, view: u32) -> Result<()> {
        let check = |p: &Project| {
            super::verify(p, view, viewport)?;
            if !self.key.selected(p, view) || Selection::of(p, view) != Some(self.selected) {
                return Err(AppError::conflict("The selected cut changed during the drag"));
            }
            Ok(())
        };
        let before = cx.edit(|p| {
            check(p)?;
            let before = bank::snapshot(p, self.key.doc)?;
            check(p)?;
            Ok(before)
        })?;
        let mut after = Content::clone(&before);
        let name = self.motion.change(cx, &mut after)?;
        cx.check()?;
        cx.edit(|p| {
            check(p)?;
            bank::commit(p, view, self.key.doc, name, before, after)?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_io::Quaternion;
    #[test]
    fn actor_root_moves_in_the_space_of_its_rotated_animation() {
        let root = Matrix4x4::from_quaternion(Quaternion::from_axis_angle(Vector3::UNIT_Y, 1.3))
            * Matrix4x4::from_translation(Vector3::new(4., 9., 10.));
        let actor = Matrix4x4::from_translation(Vector3::new(7., -3., 12.));
        // The gizmo consumes decomposed fields. Transform::from_matrix preserves an opaque matrix instead.
        let pose = (actor * root).decompose();
        let from = Transform::new(pose.translation, pose.rotation.unwrap().normalize(), Vector3::ONE);
        let mut drag = Drag {
            what: Target { ticket: 7, selection: Selection::Actor(12), at: 3. },
            mode: GizmosMode::Translate,
            from,
            to: from,
            is_over: true,
        };
        assert!(actor_delta(&drag, root).is_none());
        drag.to.position += Vector3::UNIT_X;
        let next = actor * actor_delta(&drag, root).unwrap() * root;
        assert!((next.translation() - drag.to.position).length() < 0.0001);
        drag.mode = GizmosMode::Rotate;
        drag.to.rotation = Quaternion::from_axis_angle(Vector3::UNIT_Z, 1.1);
        let next = actor * actor_delta(&drag, root).unwrap() * root;
        assert!((next.translation() - drag.from.position).length() < 0.0001);
        assert!((Vector3::UNIT_Y.transform_normal(&next) - Vector3::UNIT_Y.rotate(drag.to.rotation)).length() < 0.0001);
    }
}
