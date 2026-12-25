//! Ties the selected bone to another one, or lets it point somewhere (`AnimationConstraintsTool.cs`).

use sb_clip::editable::{aim, aim_axis, child_of, EditableClip, Span};
use sb_contract::{AppError, Project, Registry, Result};
use sb_io::Vector3;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bank::{edit_clip, editable_clip, opened};
use crate::keying::{edits::current, load, selected_bones, Tracks};

pub(super) fn register(r: &mut Registry) {
    r.task("animation/constraints", |cx, args: OfConstraint| {
        load(&cx, args.clip)?;
        cx.read(|project| state(project, args))
    });
    r.edit("animation/constraints/add", add);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfAnimationConstraint")]
struct OfConstraint {
    clip: u32,
    /// The first frame.
    frame: usize,
    target: AimTarget,
}

/// Where a bone is to point.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "AnimationAimTarget")]
struct AimTarget {
    /// Null for a place in the world.
    bone: Option<usize>,
    /// From that bone, along its axes, or the place itself.
    offset: [f32; 3],
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationConstraints")]
struct State {
    clip: u32,
    frames: usize,
    /// The one that is tied.
    bone: usize,
    /// All bones of the skeleton.
    bones: Vec<String>,
    /// The upper and lower bone that bend when it moves. Null when it ends no limb.
    limb: Option<[String; 2]>,
    /// The axis that would point at the target, such as `+X`.
    axis: String,
}

/// The selected bone, if the clip moves it.
fn bone(project: &Project, tracks: &Tracks) -> Option<usize> {
    let main = *selected_bones(project).first()?;
    usize::try_from(main).ok().filter(|_| tracks.of(main).is_some())
}

/// Null when no bone is selected that the clip moves.
fn state(project: &Project, args: OfConstraint) -> Result<Option<State>> {
    let open = opened(project)?;
    let clip: &EditableClip = &*editable_clip(project, args.clip)?;
    let tracks = Tracks::new(open, clip);
    let Some(bone) = bone(project, &tracks) else { return Ok(None) };
    let name = |bone: usize| tracks.skeleton.bones[bone].name.to_string();
    let limb = crate::keying::edits::limb(project, &tracks);
    let [x, y, z] = args.target.offset;
    let target = args.target.bone.filter(|bone| *bone < tracks.skeleton.bones.len());
    let axis = aim_axis(clip, tracks.skeleton, bone, target, Vector3 { x, y, z }, args.frame);
    Ok(Some(State {
        clip: args.clip,
        frames: clip.frame_count(),
        bone,
        bones: tracks.skeleton.bones.iter().map(|bone| bone.name.to_string()).collect(),
        limb: limb.map(|limb| [name(limb.bones[0]), name(limb.bones[1])]),
        axis: axis_name(axis).to_owned(),
    }))
}

fn axis_name(axis: Vector3) -> &'static str {
    match axis {
        Vector3 { x, .. } if x > 0.5 => "+X",
        Vector3 { x, .. } if x < -0.5 => "-X",
        Vector3 { y, .. } if y > 0.5 => "+Y",
        Vector3 { y, .. } if y < -0.5 => "-Y",
        Vector3 { z, .. } if z > 0.0 => "+Z",
        _ => "-Z",
    }
}

/// Puts a constraint of the selected bone on a layer of its own.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "AddAnimationConstraint")]
struct Add {
    clip: u32,
    /// The bone that it was set up for.
    bone: usize,
    first: usize,
    last: usize,
    /// Over how many frames before and after it comes in and goes.
    blend: usize,
    constraint: Constraint,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "AnimationConstraint")]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
enum Constraint {
    /// It stays where it is relative to another bone in a frame.
    ChildOf {
        bone: usize,
        reference: usize,
        keep_rotation: bool,
    },
    Aim {
        target: AimTarget,
    },
}

fn add(project: &mut Project, args: Add) -> Result<()> {
    let clip = current(project, args.clip)?;
    let open = opened(project)?;
    let tracks = Tracks::new(open, &clip);
    let (words, skeleton) = (tracks.words, tracks.skeleton);
    if bone(project, &tracks) != Some(args.bone) {
        return Err(AppError::conflict("Another bone was selected meanwhile"));
    }
    let Add { bone, first, last, blend, .. } = args;
    if last < first || last >= clip.frame_count() {
        return Err(AppError::invalid(format!("The clip has no frames {first} to {last}")));
    }
    let name = |bone: usize| {
        let found = skeleton.bones.get(bone).map(|bone| bone.name.to_string());
        found.ok_or_else(|| AppError::not_found("The skeleton has no such bone"))
    };
    let (own, span) = (name(bone)?, Span { first, last, blend });
    let (layer, done) = match args.constraint {
        Constraint::ChildOf { bone: other, reference, keep_rotation } => {
            if other == bone {
                return Err(AppError::invalid("A bone can't follow itself"));
            }
            let layer = words.format("ANIM_Constraints_Child_Of_Layer", &[&own, &name(other)?, &first, &last]);
            let done = child_of(&clip, skeleton, [bone, other], reference, span, keep_rotation, &layer);
            (layer, done)
        }
        Constraint::Aim { target: AimTarget { bone: target, offset } } => {
            if target.is_none() && offset == [0.0; 3] {
                return Err(AppError::invalid("The bone has nothing to point at"));
            }
            let to = match target {
                Some(target) => name(target)?,
                None => words.get("ANIM_Constraints_Point").to_owned(),
            };
            let layer = words.format("ANIM_Constraints_Aim_Layer", &[&own, &to, &first, &last]);
            let [x, y, z] = offset;
            let done = aim(&clip, skeleton, bone, target, Vector3 { x, y, z }, span, &layer);
            (layer, done)
        }
    };
    let title = words.format("ANIM_Action_Constraint", &[&layer, &open.source(args.clip)?.name]);
    let text = words.format("ANIM_Constraints_Done", &[&layer, &done.frames]);
    edit_clip(project, args.clip, done.clip, title)?;
    tracing::info!("{text}");
    Ok(())
}
