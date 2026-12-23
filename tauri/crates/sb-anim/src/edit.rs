//! Changing which animation a binding plays, and adding skeletons, in a document that was read.
//!
//! What a game's files can hold depends on its SDK. Havok 5.x (Demon's Souls) has no spline class: its own clips are
//! wavelet or delta compressed, which nothing encodes, so an edited one is stored frame by frame. The class registry of
//! Dark Souls Remastered comes from its files, which have no such clip, so it can only have splines. The files of Dark
//! Souls 1 and 2 (Havok 2010 and 2012) can't be edited.

use crate::views::{int, sdk, Binding};
use crate::QsTransform;
use sb_havok::{HavokDocument, HavokSdk, ObjectGraph, ObjectId, Record, Value};
use sb_io::{Error, Result, Vector4};
use std::sync::Arc;

/// What differs between two animations. The rest of a new one (annotation tracks, root motion) is taken from the one it
/// replaces.
#[derive(Debug, Clone, PartialEq)]
pub enum AnimationContent {
    Spline(SplineContent),
    Interleaved(InterleavedContent),
}

/// The fields of an hkaSplineCompressedAnimation, as [`encode`](crate::spline::encode) gives them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SplineContent {
    pub duration: f32,
    pub transform_track_count: usize,
    pub float_track_count: usize,
    pub frame_count: usize,
    pub block_count: usize,
    pub max_frames_per_block: usize,
    /// The size of the masks at the start of each block, padded to 4 bytes.
    pub mask_and_quantization_size: usize,
    pub block_duration: f32,
    pub block_inverse_duration: f32,
    pub frame_duration: f32,
    pub data: Vec<u8>,
    pub block_offsets: Vec<u32>,
    pub float_block_offsets: Vec<u32>,
}

/// The fields of an hkaInterleavedUncompressedAnimation: every frame of every track.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InterleavedContent {
    pub duration: f32,
    pub transform_track_count: usize,
    pub float_track_count: usize,
    /// Frame by frame.
    pub transforms: Vec<QsTransform>,
    /// Frame by frame.
    pub floats: Vec<f32>,
}

/// A root motion: hkaDefaultAnimatedReferenceFrame.
#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceFrameContent {
    /// The direction the character's head points to.
    pub up: Vector4,
    /// The direction the character faces.
    pub forward: Vector4,
    pub duration: f32,
    /// Spread evenly over the duration: x, y and z are where the root is, w is how far it has turned in radians.
    pub samples: Vec<Vector4>,
}

impl Default for ReferenceFrameContent {
    fn default() -> Self {
        Self {
            up: Vector4::new(0.0, 1.0, 0.0, 0.0),
            forward: Vector4::new(0.0, 0.0, 1.0, 0.0),
            duration: 0.0,
            samples: Vec::new(),
        }
    }
}

/// A skeleton to add. Names that share one allocation are written to the file once.
#[derive(Debug, Clone, PartialEq)]
pub struct NewSkeleton {
    pub name: Arc<str>,
    pub bones: Vec<NewBone>,
}

/// A bone of a [`NewSkeleton`].
#[derive(Debug, Clone, PartialEq)]
pub struct NewBone {
    pub name: Arc<str>,
    /// -1 for a root.
    pub parent: i16,
    pub reference_pose: QsTransform,
}

/// Whether the file can have spline compressed clips.
pub fn writes_spline(document: &HavokDocument) -> bool {
    can_edit(&document.objects) && sdk(&document.objects) != HavokSdk::Hk5x
}

/// Whether the file can have clips stored frame by frame.
pub fn writes_interleaved(document: &HavokDocument) -> bool {
    can_edit(&document.objects) && sdk(&document.objects) != HavokSdk::Hk2015
}

fn can_edit(objects: &ObjectGraph) -> bool {
    !matches!(sdk(objects), HavokSdk::Hk2010 | HavokSdk::Hk2012)
}

/// The bindings of the file's animation container, in its order. These are the ones that can be edited.
pub fn container_bindings(document: &HavokDocument) -> Result<Vec<Binding<'_>>> {
    let ids = pointers(&document.objects[container(document)?], "bindings");
    Ok(ids.filter_map(|id| Binding::of(&document.objects, id)).collect())
}

/// Gives a binding a new animation, in place of its old one both in the binding and in the container's list. The old
/// animation's annotation tracks and root motion go over to it, unless there is a new root motion. Every other object
/// stays as it was. Returns the new animation.
pub fn replace_animation(
    document: &mut HavokDocument,
    binding: ObjectId,
    content: AnimationContent,
    reference_frame: Option<ReferenceFrameContent>,
) -> Result<ObjectId> {
    let container = container_of(document, binding, "The binding isn't one of this container's.")?;
    match content {
        AnimationContent::Spline(_) if !writes_spline(document) => {
            return Err(Error::unsupported("This game's Havok files can't hold spline compressed clips."));
        }
        AnimationContent::Interleaved(_) if !writes_interleaved(document) => {
            return Err(Error::unsupported("This game's Havok files can't hold interleaved clips."));
        }
        _ => {}
    }

    let objects = &mut document.objects;
    let old = objects[binding].pointer("animation")?;
    let mut created = match content {
        AnimationContent::Spline(spline) => {
            let mut record = spline_record(objects, spline)?;
            let endian = old.map(|old| &objects[old]).filter(|old| old.ty().is_a("hkaSplineCompressedAnimation"));
            record.set("endian", endian.map_or(0, |old| int(old, "endian")))?;
            record
        }
        AnimationContent::Interleaved(interleaved) => interleaved_record(objects, interleaved)?,
    };
    if let Some(old) = old {
        for field in ["extractedMotion", "annotationTracks"] {
            if let (Some(new), Some(value)) = (created.get_mut(field), objects[old].get(field)) {
                *new = value.clone();
            }
        }
    }

    if let Some(frame) = reference_frame {
        // In the old one's object if there is one, so that the rest of that stays as it was read
        let is_frame = |id: &ObjectId| objects[*id].ty().is_a("hkaDefaultAnimatedReferenceFrame");
        let motion = match created.pointer("extractedMotion")?.filter(is_frame) {
            Some(motion) => motion,
            None => objects.create("hkaDefaultAnimatedReferenceFrame")?,
        };
        let record = &mut objects[motion];
        record.set("up", frame.up)?;
        record.set("forward", frame.forward)?;
        record.set("duration", frame.duration)?;
        record.set("referenceFrameSamples", frame.samples)?;
        created.set("extractedMotion", motion)?;
    }

    let created = objects.add(created);
    objects[binding].set("animation", created)?;
    let animations = objects[container].list_mut::<Value>("animations")?;
    match animations.iter_mut().find(|value| old.is_some() && **value == Value::Pointer(old)) {
        Some(value) => *value = created.into(),
        None => animations.push(created.into()),
    }
    Ok(created)
}

fn spline_record(objects: &ObjectGraph, content: SplineContent) -> Result<Record> {
    let mut record = objects.new_record("hkaSplineCompressedAnimation")?;
    record.set("type", 3)?;
    record.set("duration", content.duration)?;
    record.set("numberOfTransformTracks", content.transform_track_count as u64)?;
    record.set("numberOfFloatTracks", content.float_track_count as u64)?;
    record.set("numFrames", content.frame_count as u64)?;
    record.set("numBlocks", content.block_count as u64)?;
    record.set("maxFramesPerBlock", content.max_frames_per_block as u64)?;
    record.set("maskAndQuantizationSize", content.mask_and_quantization_size as u64)?;
    record.set("blockDuration", content.block_duration)?;
    record.set("blockInverseDuration", content.block_inverse_duration)?;
    record.set("frameDuration", content.frame_duration)?;
    record.set("blockOffsets", content.block_offsets)?;
    record.set("floatBlockOffsets", content.float_block_offsets)?;
    record.set("data", content.data)?;
    Ok(record)
}

fn interleaved_record(objects: &ObjectGraph, content: InterleavedContent) -> Result<Record> {
    let hk5x = sdk(objects) == HavokSdk::Hk5x;
    let class = if hk5x { "hkaInterleavedSkeletalAnimation" } else { "hkaInterleavedUncompressedAnimation" };
    let mut record = objects.new_record(class)?;
    record.set("type", 1)?;
    record.set("duration", content.duration)?;
    // Havok 5.1 files have the one count, 5.5 files the other two
    let counts = [
        ("numberOfTransformTracks", content.transform_track_count),
        ("numberOfFloatTracks", content.float_track_count),
        ("numberOfTracks", content.transform_track_count),
    ];
    for (field, count) in counts {
        if record.get(field).is_some() {
            record.set(field, count as u64)?;
        }
    }
    let transforms = content.transforms.into_iter().map(|transform| transform_record(objects, transform));
    record.set("transforms", transforms.collect::<Result<Vec<_>>>()?)?;
    record.set("floats", content.floats)?;
    Ok(record)
}

fn transform_record(objects: &ObjectGraph, transform: QsTransform) -> Result<Record> {
    let mut record = objects.new_record("hkQsTransform")?;
    transform.to_record(&mut record)?;
    Ok(record)
}

/// Adds a skeleton, and a binding named as it is, with a transform track for each bone in order and no animation yet:
/// give it one with [`replace_animation`], then name its tracks with [`set_track_names`]. This is what a new actor in a
/// cutscene cut needs. Returns the binding.
pub fn add_skeleton_binding(document: &mut HavokDocument, skeleton: NewSkeleton) -> Result<ObjectId> {
    let container = container(document)?;
    let objects = &mut document.objects;
    if sdk(objects) == HavokSdk::Hk5x {
        return Err(Error::unsupported("This game's Havok files can't have skeletons added."));
    }

    let (mut parents, mut bones, mut poses) = (Vec::new(), Vec::new(), Vec::new());
    for NewBone { name, parent, reference_pose } in skeleton.bones {
        let mut bone = objects.new_record("hkaBone")?;
        bone.set("name", name)?;
        bones.push(bone);
        parents.push(parent);
        poses.push(transform_record(objects, reference_pose)?);
    }
    let tracks: Vec<i16> = (0..bones.len()).map(|i| i as i16).collect();

    let mut created = objects.new_record("hkaSkeleton")?;
    created.set("name", skeleton.name.clone())?;
    created.set("parentIndices", parents)?;
    created.set("bones", bones)?;
    created.set("referencePose", poses)?;
    let mut binding = objects.new_record("hkaAnimationBinding")?;
    binding.set("originalSkeletonName", skeleton.name)?;
    binding.set("transformTrackToBoneIndices", tracks)?;

    let (created, binding) = (objects.add(created), objects.add(binding));
    objects[container].list_mut::<Value>("skeletons")?.push(created.into());
    objects[container].list_mut::<Value>("bindings")?.push(binding.into());
    Ok(binding)
}

/// Gives the binding's animation one annotation track for each name, without annotations, as the clips of cutscene cuts
/// have one for each transform track.
pub fn set_track_names(document: &mut HavokDocument, binding: ObjectId, names: &[Arc<str>]) -> Result<()> {
    if sdk(&document.objects) == HavokSdk::Hk5x {
        return Err(Error::unsupported("This game's Havok files can't have track names set."));
    }
    let message = "The binding isn't one of this container's, or has no animation.";
    container_of(document, binding, message)?;
    let objects = &mut document.objects;
    let animation = objects[binding].pointer("animation")?.ok_or_else(|| Error::invalid_operation(message))?;
    let track = |name: &Arc<str>| {
        let mut track = objects.new_record("hkaAnnotationTrack")?;
        track.set("trackName", name.clone())?;
        Ok(track)
    };
    let tracks = names.iter().map(track).collect::<Result<Vec<_>>>()?;
    objects[animation].set("annotationTracks", tracks)
}

/// The first animation container of a file that can be edited.
fn container(document: &HavokDocument) -> Result<ObjectId> {
    let first = document.objects.objects_of("hkaAnimationContainer").next();
    let found = first.filter(|_| can_edit(&document.objects)).map(|(id, _)| id);
    found.ok_or_else(|| Error::invalid_operation("The file has no animation container."))
}

/// The container, if the binding is one of its own.
fn container_of(document: &HavokDocument, binding: ObjectId, message: &str) -> Result<ObjectId> {
    let container = container(document)?;
    let is_own = pointers(&document.objects[container], "bindings").any(|id| id == binding);
    if !is_own || Binding::of(&document.objects, binding).is_none() {
        return Err(Error::invalid_operation(message));
    }
    Ok(container)
}

/// The objects a list points at.
fn pointers<'a>(record: &'a Record, field: &str) -> impl Iterator<Item = ObjectId> + 'a {
    crate::views::list::<Value>(record, field).iter().filter_map(|value| match value {
        Value::Pointer(id) => *id,
        _ => None,
    })
}
