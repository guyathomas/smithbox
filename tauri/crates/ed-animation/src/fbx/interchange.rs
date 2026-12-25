//! Skeletons and clips as they go into FBX files, and takes of such files as clips.
//!
//! The scale of a bone moves and shears its children in an FBX file. In the viewport it doesn't: scales add up apart from the rest.
//! So where bones with children are scaled, their transforms are worked out from where the viewport has them.

use sb_anim::QsTransform;
use sb_clip::editable::{
    retarget, twist_angle, ClipData, ClipFrames, ClipImportSource, EditableClip, ImportMissingBones, ImportRootMotion,
    OffsetLayer, RetargetMap, RetargetSettings,
};
use sb_fbx::interchange::{InterchangeClip, InterchangeJoint, InterchangeSkeleton, InterchangeTransform};
use sb_fbx::{is_leaf_bone, FbxImportedTake};
use sb_io::{Matrix4x4, Quaternion, Result, Vector3, Vector4};
use sb_resources::animation_data::{BlendMode, Bone, SkeletonData};

/// Compressed clips have scales that are off by a tenth of this.
const SCALE_TOLERANCE: f32 = 1e-4;

/// The least scale in a matrix. The games hide parts by scaling them to 0, and then it couldn't be inverted.
const MIN_SCALE: f32 = 1e-4;

/// The parent of a bone, unless the skeleton is damaged.
fn parent(skeleton: &SkeletonData, bone: usize) -> Option<usize> {
    skeleton.bones[bone].parent.filter(|&parent| parent < skeleton.bones.len() && parent != bone)
}

fn divide(a: Vector3, b: Vector3) -> Vector3 {
    let divide = |a: f32, b: f32| if b != 0.0 { a / b } else { a };
    Vector3::new(divide(a.x, b.x), divide(a.y, b.y), divide(a.z, b.z))
}

fn clamped(scale: Vector3) -> Vector3 {
    let clamp = |value: f32| match value {
        _ if value.abs() >= MIN_SCALE || value.is_nan() => value,
        0.0 => MIN_SCALE,
        _ => MIN_SCALE.copysign(value),
    };
    Vector3::new(clamp(scale.x), clamp(scale.y), clamp(scale.z))
}

/// The scale of a matrix, and the rest of it.
fn decomposed(matrix: &Matrix4x4) -> QsTransform {
    let parts = matrix.decompose();
    let rotation = parts.rotation.unwrap_or(Quaternion::IDENTITY);
    QsTransform { translation: parts.translation, rotation, scale: parts.scale }
}

fn interchange(local: &QsTransform) -> InterchangeTransform {
    InterchangeTransform { translation: local.translation, rotation: local.rotation.normalize(), scale: local.scale }
}

/// What a clip has for a bone as the viewport plays it: an additive one goes on the reference pose.
fn on_reference(sampled: &QsTransform, reference: &QsTransform, mode: BlendMode) -> QsTransform {
    let rotation = match mode {
        BlendMode::Normal => return *sampled,
        BlendMode::AdditiveChildSpace => reference.rotation * sampled.rotation,
        BlendMode::AdditiveParentSpace => sampled.rotation * reference.rotation,
    };
    QsTransform {
        translation: reference.translation + sampled.translation,
        rotation,
        scale: reference.scale * sampled.scale,
    }
}

/// The other way round.
fn from_reference(pose: &QsTransform, reference: &QsTransform, mode: BlendMode) -> QsTransform {
    let back = reference.rotation.normalize().inverse();
    let rotation = match mode {
        BlendMode::Normal => return *pose,
        BlendMode::AdditiveChildSpace => back * pose.rotation,
        BlendMode::AdditiveParentSpace => pose.rotation * back,
    };
    QsTransform {
        translation: pose.translation - reference.translation,
        rotation: rotation.normalize(),
        scale: divide(pose.scale, reference.scale),
    }
}

/// Whether a bone with children is scaled. Alone the scale of the last one is the same in both.
fn has_scaled_parent(skeleton: &SkeletonData, local: impl Fn(usize) -> QsTransform) -> bool {
    let is_scaled = |bone: usize| {
        let Vector3 { x, y, z } = local(bone).scale;
        [x, y, z].into_iter().any(|scale| (scale - 1.0).abs() > SCALE_TOLERANCE)
    };
    (0..skeleton.bones.len()).filter_map(|bone| parent(skeleton, bone)).any(is_scaled)
}

/// Where the viewport has every bone.
fn viewport_worlds(skeleton: &SkeletonData, local: impl Fn(usize) -> QsTransform) -> Vec<Matrix4x4> {
    let count = skeleton.bones.len();
    let (mut rigid, mut scales) = (vec![Matrix4x4::IDENTITY; count], vec![Vector3::ONE; count]);
    let mut worlds = vec![Matrix4x4::IDENTITY; count];
    for bone in skeleton.order() {
        let own = local(bone);
        (rigid[bone], scales[bone]) = match parent(skeleton, bone) {
            Some(parent) => (own.matrix() * rigid[parent], own.scale * scales[parent]),
            None => (own.matrix(), own.scale),
        };
        worlds[bone] = Matrix4x4::from_scale(clamped(scales[bone])) * rigid[bone];
    }
    worlds
}

/// The transforms with which an FBX file has the bones at these places. That is exact for scales that are the same along all axes.
fn fbx_locals(skeleton: &SkeletonData, worlds: &[Matrix4x4]) -> Vec<InterchangeTransform> {
    let local = |bone: usize| {
        let above = parent(skeleton, bone).and_then(|parent| worlds[parent].invert());
        interchange(&decomposed(&above.map_or(worlds[bone], |above| worlds[bone] * above)))
    };
    (0..worlds.len()).map(local).collect()
}

/// The transform relative to the parent with which the viewport has a bone at a place.
fn viewport_local(world: &Matrix4x4, parent: Option<&Matrix4x4>) -> QsTransform {
    let own = decomposed(world);
    let (mut rigid, mut scale) = (own.matrix(), own.scale);
    if let Some(parent) = parent {
        let parent = decomposed(parent);
        if let Some(back) = parent.matrix().invert() {
            rigid = rigid * back;
        }
        scale = divide(scale, parent.scale);
    }
    let local = decomposed(&rigid);
    QsTransform { translation: local.translation, rotation: local.rotation.normalize(), scale }
}

pub fn skeleton(skeleton: &SkeletonData) -> InterchangeSkeleton {
    let reference = |bone: usize| skeleton.bones[bone].reference_pose;
    let rest = match has_scaled_parent(skeleton, reference) {
        true => fbx_locals(skeleton, &viewport_worlds(skeleton, reference)),
        false => skeleton.bones.iter().map(|bone| interchange(&bone.reference_pose)).collect(),
    };
    let joint = |(bone, rest): (usize, InterchangeTransform)| InterchangeJoint {
        name: skeleton.bones[bone].name.clone(),
        parent: parent(skeleton, bone),
        rest,
    };
    InterchangeSkeleton { name: skeleton.name.clone(), joints: rest.into_iter().enumerate().map(joint).collect() }
}

/// The name of a float track in a file: that of its slot, or `float3`.
fn float_name(clip: &EditableClip, skeleton: &SkeletonData, track: usize) -> String {
    let slot = match &*clip.float_track_to_slot {
        [] => Some(track),
        slots => slots.get(track).and_then(|&slot| usize::try_from(slot).ok()),
    };
    let name = slot.and_then(|slot| skeleton.float_slots.get(slot)).map(|slot| &slot.name);
    match name.filter(|name| !name.is_empty()) {
        Some(name) => name.clone(),
        None => format!("float{}", slot.map_or(track, |slot| slot.max(track))),
    }
}

/// A clip as it plays, with its keys. `notes` gets what the user should know about it.
pub fn clip(clip: &EditableClip, skeleton: &SkeletonData, name: &str, notes: &mut Vec<String>) -> InterchangeClip {
    let clip = clip.baked();
    let bones = skeleton.bones.len();
    let tracks = clip.bone_tracks(bones);
    let frames = clip.frame_count();
    let local = |bone: usize, frame: usize| {
        let reference = &skeleton.bones[bone].reference_pose;
        tracks[bone]
            .map_or(*reference, |track| on_reference(&clip.frames.pose(frame)[track], reference, clip.blend_mode))
    };
    let is_scaled = (0..frames).any(|frame| has_scaled_parent(skeleton, |bone| local(bone, frame)));
    let samples = if is_scaled {
        // Also the bones that the clip doesn't move, as they follow the scales of their parents
        let mut samples = vec![Vec::with_capacity(frames); bones];
        for frame in 0..frames {
            let locals = fbx_locals(skeleton, &viewport_worlds(skeleton, |bone| local(bone, frame)));
            samples.iter_mut().zip(locals).for_each(|(samples, local)| samples.push(local));
        }
        notes.push("bone scale written as the viewport shows it".to_owned());
        samples.into_iter().map(Some).collect()
    } else {
        let moved = |bone: usize| (0..frames).map(|frame| interchange(&local(bone, frame))).collect();
        (0..bones).map(|bone| tracks[bone].map(|_| moved(bone))).collect()
    };
    let mode = clip.blend_mode;
    if clip.blend_mode != BlendMode::Normal {
        notes.push(format!("additive ({mode:?}): exported on the reference pose"));
    }

    let frame_rate = if clip.frame_duration > 0.0 { 1.0 / f64::from(clip.frame_duration) } else { 30.0 };
    let up = clip.up_axis();
    let root = |sample: &Vector4| InterchangeTransform {
        translation: sample.xyz(),
        rotation: Quaternion::from_axis_angle(up, sample.w),
        scale: Vector3::ONE,
    };
    let float = |track: usize| {
        let values = (0..frames).map(|frame| clip.frames.floats(frame)[track]).collect();
        (float_name(clip, skeleton, track), values)
    };
    InterchangeClip {
        name: name.to_owned(),
        frame_rate,
        frame_count: frames,
        tracks: samples,
        root_motion: clip.frames.root_motion().map(|motion| motion.iter().map(root).collect()),
        comment: format!(
            "Smithbox clip={name}; skeleton={}; blend={mode:?}; fps={}; tracks={}",
            skeleton.name,
            rounded(frame_rate, 3),
            clip.track_count()
        ),
        floats: (0..clip.frames.float_track_count()).map(float).collect(),
    }
}

/// A number with up to so many decimals, as `0.###` writes it.
pub(super) fn rounded(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.') } else { &text };
    if text == "-0" { "0" } else { text }.to_owned()
}

/// What of a clip came from a file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImportReport {
    pub tracks: usize,
    pub matched: usize,
    /// Those of them that the file doesn't move.
    pub still: usize,
    /// The bones of the clip that the file doesn't have.
    pub unmatched: Vec<String>,
    pub unused_joints: usize,
    pub frames: usize,
    pub has_root_motion: bool,
    /// The bone that root motion was taken from.
    pub root_bone: Option<String>,
    pub floats: usize,
    pub notes: Vec<String>,
}

const NO_ROOT_NODE: &str = "the file has no root motion node: the clip's root motion kept";

/// The motion of a clip with another number of frames. It stays where it ended.
fn kept_motion(clip: &EditableClip, frames: usize) -> Option<Vec<Vector4>> {
    let motion = clip.frames.root_motion()?;
    Some((0..frames).map(|frame| motion[frame.min(motion.len() - 1)]).collect())
}

/// Without root motion a clip would keep that of the anibnd when it is exported, so one that had some stands still.
fn no_motion(clip: &EditableClip, frames: usize) -> Option<Vec<Vector4>> {
    clip.frames.root_motion().map(|_| vec![Vector4::ZERO; frames])
}

fn with_motion(clip: &EditableClip, motion: Option<Vec<Vector4>>) -> Result<EditableClip> {
    let frames = &clip.frames;
    let count = frames.count();
    let transforms = (0..count).flat_map(|frame| frames.pose(frame).iter().copied()).collect();
    let floats = (0..count).flat_map(|frame| frames.floats(frame).iter().copied()).collect();
    let shape = [frames.track_count(), frames.float_track_count()];
    Ok(clip.with_frames(ClipFrames::new(count, shape, transforms, floats, motion)?))
}

/// A take on a clip whose place it is to have. It keeps the clip's tracks, frame rate, blend mode and floats, but not its keys: they go
/// into the frames first. Bones are matched by name and in model space, so neither the rest pose of the file nor the way its bones are
/// turned matters.
pub fn imported(
    template: &EditableClip,
    skeleton: &SkeletonData,
    take: &FbxImportedTake,
    how: &ClipImportSource,
    report: &mut ImportReport,
) -> Result<EditableClip> {
    let base = template.baked();
    let (frames, count) = (take.frame_count, skeleton.bones.len());
    let tracks = base.bone_tracks(count);
    let from_file: Vec<_> = skeleton.bones.iter().map(|bone| take.world_of(&bone.name)).collect();
    let track_bones: Vec<_> = (0..base.track_count()).map(|t| base.bone_of(t).filter(|&bone| bone < count)).collect();

    report.tracks = base.track_count();
    report.frames = frames;
    for &bone in track_bones.iter().flatten() {
        let name = &skeleton.bones[bone].name;
        if from_file[bone].is_none() {
            report.unmatched.push(name.clone());
            continue;
        }
        report.matched += 1;
        report.still += usize::from(!take.is_animated(name));
    }
    let is_bone = |name: &str| skeleton.bones.iter().any(|bone| bone.name == name);
    report.unused_joints = take.world.keys().filter(|name| !is_leaf_bone(name) && !is_bone(name)).count();

    let order = skeleton.order();
    let mut transforms = Vec::with_capacity(frames * base.track_count());
    let mut floats = Vec::with_capacity(frames * base.frames.float_track_count());
    let mut worlds = vec![Matrix4x4::IDENTITY; count];
    for frame in 0..frames {
        let own = frame.min(base.frame_count() - 1);
        for &bone in &order {
            if let Some(file) = from_file[bone] {
                worlds[bone] = file[frame];
                continue;
            }
            let reference = &skeleton.bones[bone].reference_pose;
            let track = tracks[bone].filter(|_| how.missing_bones == ImportMissingBones::KeepClip);
            let local = track
                .map_or(*reference, |track| on_reference(&base.frames.pose(own)[track], reference, base.blend_mode));
            let (mut rigid, mut scale) = (local.matrix(), local.scale);
            if let Some(parent) = parent(skeleton, bone) {
                let parent = decomposed(&worlds[parent]);
                rigid = rigid * parent.matrix();
                scale *= parent.scale;
            }
            worlds[bone] = Matrix4x4::from_scale(clamped(scale)) * rigid;
        }
        for (track, bone) in track_bones.iter().enumerate() {
            let Some(bone) = *bone else {
                transforms.push(base.frames.pose(own)[track]);
                continue;
            };
            let local = viewport_local(&worlds[bone], parent(skeleton, bone).map(|parent| &worlds[parent]));
            transforms.push(local);
        }
        floats.extend_from_slice(base.frames.floats(own));
    }
    turn_the_short_way(&mut transforms, &track_bones);
    for (at, local) in transforms.iter_mut().enumerate() {
        if let Some(bone) = track_bones[at % track_bones.len()] {
            *local = from_reference(local, &skeleton.bones[bone].reference_pose, base.blend_mode);
        }
    }

    let float_tracks = base.frames.float_track_count();
    for track in 0..float_tracks {
        let Some(values) = take.floats.get(&float_name(base, skeleton, track)).filter(|values| !values.is_empty())
        else {
            continue;
        };
        report.floats += 1;
        for frame in 0..frames {
            floats[frame * float_tracks + track] = values[frame.min(values.len() - 1)];
        }
    }

    let motion = match how.root_motion {
        ImportRootMotion::FromNode => match take.animated_root_motion() {
            Some(node) => {
                report.has_root_motion = true;
                Some(root_samples(node, base.up_axis()))
            }
            None => kept_motion(base, frames).inspect(|_| report.notes.push(NO_ROOT_NODE.to_owned())),
        },
        ImportRootMotion::Keep => kept_motion(base, frames),
        // Below
        ImportRootMotion::FromBone => None,
        ImportRootMotion::None => no_motion(base, frames),
    };
    let new = ClipFrames::new(frames, [base.track_count(), float_tracks], transforms, floats, motion)?;
    let mut made = base.edited(|clip| {
        clip.frames = new.into();
        clip.layers = vec![OffsetLayer::new(clip.layers[0].name.clone()).into()];
        clip.active_layer = 0;
    });
    if how.root_motion == ImportRootMotion::FromBone {
        made = with_root_of_bone(&made, skeleton, how.root_bone.as_deref(), base, report)?;
    }
    if base.blend_mode != BlendMode::Normal {
        report.notes.push(format!("written back as additive ({:?}) against the reference pose", base.blend_mode));
    }
    if frames != base.frame_count() && float_tracks > report.floats {
        report.notes.push("float tracks not in the file kept from the clip (held at its last frame)".to_owned());
    }
    Ok(made)
}

/// Keeps the rotations of each track in one hemisphere, so that frames blend the short way.
fn turn_the_short_way(transforms: &mut [QsTransform], tracks: &[Option<usize>]) {
    for at in tracks.len()..transforms.len() {
        let previous = transforms[at - tracks.len()].rotation;
        let rotation = &mut transforms[at].rotation;
        if tracks[at % tracks.len()].is_some() && rotation.dot(previous) < 0.0 {
            *rotation = -*rotation;
        }
    }
}

/// Takes root motion out of a bone, along the ground and with the turn. Another bone does it if that one can't.
fn with_root_of_bone(
    clip: &EditableClip,
    skeleton: &SkeletonData,
    name: Option<&str>,
    base: &EditableClip,
    report: &mut ImportReport,
) -> Result<EditableClip> {
    let still = with_motion(clip, None)?;
    let sources = still.root_motion_sources(skeleton);
    let wanted = name.and_then(|name| skeleton.bones.iter().position(|bone| bone.name == name));
    let bone = wanted.filter(|bone| sources.contains(bone)).or_else(|| {
        let first = *sources.first()?;
        if let Some(name) = name {
            let used = &skeleton.bones[first].name;
            report.notes.push(format!("root motion can't come from {name}: {used} used"));
        }
        Some(first)
    });
    let Some(bone) = bone else {
        report.notes.push("no bone root motion can come from: none added".to_owned());
        return with_motion(clip, no_motion(base, clip.frame_count()));
    };
    report.root_bone = Some(skeleton.bones[bone].name.clone());
    still.with_root_motion_of_bone(skeleton, bone, false, true)
}

/// Where a node is, and how far it has turned, adding up past half a turn.
fn root_samples(node: &[Matrix4x4], up: Vector3) -> Vec<Vector4> {
    use std::f32::consts::PI;
    let mut turn = 0.0;
    let mut last = None;
    let sample = |world: &Matrix4x4| {
        let world = decomposed(world);
        let twist = twist_angle(world.rotation, up);
        turn = match last.replace(twist) {
            None => twist,
            Some(last) => {
                let step = twist - last;
                turn + match step {
                    _ if step > PI => step - 2.0 * PI,
                    _ if step < -PI => step + 2.0 * PI,
                    _ => step,
                }
            }
        };
        world.translation.extend(turn)
    };
    node.iter().map(sample).collect()
}

/// The skeleton of a file and its take as a clip on it, to be retargeted. Scales are dropped, so that a rig in centimetres doesn't scale
/// its bones. `None` if the file has no joints.
pub fn own_skeleton(take: &FbxImportedTake) -> Result<Option<(SkeletonData, EditableClip)>> {
    if take.joints.is_empty() {
        return Ok(None);
    }
    let rigid = |world: &Matrix4x4| decomposed(world).matrix();
    let local = |worlds: &[Matrix4x4], joint: usize| {
        let above = take.joints[joint].parent.and_then(|parent| worlds[parent].invert());
        let local = decomposed(&above.map_or(worlds[joint], |above| worlds[joint] * above));
        QsTransform { rotation: local.rotation.normalize(), scale: Vector3::ONE, ..local }
    };
    let rest: Vec<_> = take.joints.iter().map(|joint| rigid(&joint.rest)).collect();
    let bones = take.joints.iter().enumerate().map(|(index, joint)| Bone {
        name: joint.name.clone(),
        parent: joint.parent,
        reference_pose: local(&rest, index),
    });
    let skeleton = SkeletonData { name: "FBX".to_owned(), bones: bones.collect(), float_slots: Vec::new() };

    let count = take.joints.len();
    let joints: Vec<_> = take.joints.iter().map(|joint| &take.world[&joint.name]).collect();
    let mut transforms = Vec::with_capacity(take.frame_count * count);
    for frame in 0..take.frame_count {
        let worlds: Vec<_> = joints.iter().map(|world| rigid(&world[frame])).collect();
        transforms.extend((0..count).map(|joint| local(&worlds, joint)));
    }
    turn_the_short_way(&mut transforms, &vec![Some(0); count]);
    let motion = take.animated_root_motion().map(|node| root_samples(node, Vector3::UNIT_Y));
    let frames = ClipFrames::new(take.frame_count, [count, 0], transforms, Vec::new(), motion)?;
    let clip = ClipData { frame_duration: (1.0 / take.frame_rate) as f32, ..ClipData::new(frames) };
    Ok(Some((skeleton, clip.into())))
}

/// A take of another skeleton on a clip of the character, see [`own_skeleton`]. `settings` is but for its root motion, which `how` says.
#[allow(clippy::too_many_arguments, reason = "Both sides have a skeleton and a clip")]
pub fn retargeted(
    template: &EditableClip,
    target: &SkeletonData,
    source: &SkeletonData,
    clip: &EditableClip,
    map: &RetargetMap,
    settings: &RetargetSettings,
    how: &ClipImportSource,
    report: &mut ImportReport,
) -> Result<EditableClip> {
    let base = template.baked();
    let from_node = how.root_motion == ImportRootMotion::FromNode;
    let has_motion = from_node && clip.frames.root_motion().is_some();
    let settings = RetargetSettings { root_motion: has_motion, ..*settings };
    let mut made = retarget(clip, source, target, map, base, &settings)?;
    let frames = made.frame_count();
    match how.root_motion {
        ImportRootMotion::FromBone => {
            made = with_root_of_bone(&made, target, how.root_bone.as_deref(), base, report)?;
        }
        ImportRootMotion::Keep | ImportRootMotion::FromNode if !has_motion => {
            if let Some(motion) = kept_motion(base, frames) {
                made = with_motion(&made, Some(motion))?;
                if from_node {
                    report.notes.push(NO_ROOT_NODE.to_owned());
                }
            }
        }
        _ => {}
    }

    report.has_root_motion = has_motion;
    report.tracks = base.track_count();
    report.frames = frames;
    for (bone, track) in base.bone_tracks(target.bones.len()).into_iter().enumerate() {
        match (track, map.sources[bone]) {
            (None, _) => {}
            (_, Some(_)) => report.matched += 1,
            _ => report.unmatched.push(target.bones[bone].name.clone()),
        }
    }
    let used: std::collections::HashSet<_> = map.sources.iter().flatten().collect();
    report.unused_joints = source.bones.len() - used.len();
    if base.blend_mode != BlendMode::Normal {
        report
            .notes
            .push(format!("the clip was additive ({:?}); the retargeted clip is a normal one", base.blend_mode));
    }
    Ok(made)
}
