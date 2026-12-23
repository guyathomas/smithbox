//! The animation classes of every SDK, read through one set of types.
//!
//! The views borrow from the document's objects. What a class of an SDK doesn't have reads as 0 or as an empty list.
//!
//! After an edit [`skeletons`], [`bindings`], [`animations`] and [`reference_frames`] also give what is new, and what
//! nothing refers to any more: that is only left out of the file.
//! [`container_bindings`](crate::edit::container_bindings) gives the bindings as they are.

use crate::quantized::{des, hk2014, Poses};
use crate::QsTransform;
use sb_havok::{Element, HavokSdk, ObjectGraph, ObjectId, Record, Value};
use sb_io::{Result, Vector4};

/// hkaSkeleton.
#[derive(Debug, Clone, Copy)]
pub struct Skeleton<'a> {
    pub name: Option<&'a str>,
    bones: Bones<'a>,
    parents: &'a [i16],
    reference_pose: &'a [Record],
    float_slots: &'a [Value],
    reference_floats: &'a [f32],
}

/// Bones are stored in the skeleton, except in Havok 5.x, where they are objects of their own.
#[derive(Debug, Clone, Copy)]
enum Bones<'a> {
    Stored(&'a [Record]),
    Pointed(&'a ObjectGraph, &'a [Value]),
}

impl<'a> Skeleton<'a> {
    /// The object as a skeleton, or None if it is something else.
    pub fn of(objects: &'a ObjectGraph, id: ObjectId) -> Option<Self> {
        let record = object_of(objects, id, "hkaSkeleton")?;
        let hk5x = is_hk5x(objects);
        Some(Self {
            name: text(record, "name"),
            bones: if hk5x {
                Bones::Pointed(objects, list(record, "bones"))
            } else {
                Bones::Stored(list(record, "bones"))
            },
            parents: list(record, "parentIndices"),
            reference_pose: list(record, "referencePose"),
            // Havok 5.x has the slots' names but not their values. The C# leaves its slots out altogether.
            float_slots: if hk5x { &[] } else { list(record, "floatSlots") },
            reference_floats: list(record, "referenceFloats"),
        })
    }

    /// The number of bones.
    pub fn bone_count(&self) -> usize {
        match self.bones {
            Bones::Stored(bones) => bones.len(),
            Bones::Pointed(_, bones) => bones.len(),
        }
    }

    /// None if the bone has no name, or if there is no such bone.
    pub fn bone_name(&self, bone: usize) -> Option<&'a str> {
        match self.bones {
            Bones::Stored(bones) => text(bones.get(bone)?, "name"),
            Bones::Pointed(objects, bones) => match bones.get(bone)? {
                Value::Pointer(id) => text(objects.get((*id)?)?, "name"),
                _ => None,
            },
        }
    }

    /// The parent bone's index, or -1 for a root and for a bone without an entry.
    pub fn parent(&self, bone: usize) -> i16 {
        self.parents.get(bone).copied().unwrap_or(-1)
    }

    /// None if the skeleton has no pose for the bone, which only happens in damaged files.
    pub fn reference_pose(&self, bone: usize) -> Option<QsTransform> {
        self.reference_pose.get(bone).map(QsTransform::from_record)
    }

    /// Float slots are named values beside the bones, such as a cutscene camera's field of view (`cam0010_FOV`).
    pub fn float_slot_count(&self) -> usize {
        self.float_slots.len()
    }

    /// None if the slot has no name, or if there is no such slot.
    pub fn float_slot_name(&self, slot: usize) -> Option<&'a str> {
        match self.float_slots.get(slot)? {
            Value::String(name) => name.as_deref(),
            _ => None,
        }
    }

    /// The slot's value when no float track drives it.
    pub fn reference_float(&self, slot: usize) -> f32 {
        self.reference_floats.get(slot).copied().unwrap_or(0.0)
    }
}

/// hkaAnimationBinding: which bone each transform track of an animation drives.
#[derive(Debug, Clone, Copy)]
pub struct Binding<'a> {
    pub id: ObjectId,
    /// The animation's object, whatever its kind: see [`Animation::of`].
    pub animation: Option<ObjectId>,
    /// The name of the skeleton the clip was made for. A file with several skeletons and clips, such as a cutscene cut,
    /// pairs them by this name. Havok 5.x has none.
    pub original_skeleton_name: Option<&'a str>,
    /// Empty when the tracks are in bone order. Havok 5.1 files have such a list under another name, which the C#
    /// doesn't look at either.
    pub transform_track_to_bone_indices: &'a [i16],
    /// Which float slot each float track drives. Empty when the tracks are in slot order.
    pub float_track_to_float_slot_indices: &'a [i16],
    /// 0 normal, 1 additive (deprecated, in the parent's space), 2 additive.
    pub blend_hint: i32,
}

impl<'a> Binding<'a> {
    /// The object as a binding, or None if it is something else.
    pub fn of(objects: &'a ObjectGraph, id: ObjectId) -> Option<Self> {
        let record = object_of(objects, id, "hkaAnimationBinding")?;
        let hk5x = is_hk5x(objects);
        Some(Self {
            id,
            animation: record.pointer("animation").unwrap_or_default(),
            original_skeleton_name: text(record, "originalSkeletonName"),
            transform_track_to_bone_indices: list(record, "transformTrackToBoneIndices"),
            float_track_to_float_slot_indices: if hk5x { &[] } else { list(record, "floatTrackToFloatSlotIndices") },
            blend_hint: int(record, "blendHint"),
        })
    }
}

/// An animation of a kind that can be decoded.
#[derive(Debug, Clone, Copy)]
pub enum Animation<'a> {
    Spline(SplineAnimation<'a>),
    Interleaved(InterleavedAnimation<'a>),
    Quantized(QuantizedAnimation<'a>),
}

impl<'a> Animation<'a> {
    /// The object as an animation, or None if it is something else or of a kind nothing here decodes, such as the
    /// ACL-compressed clips of AC6.
    pub fn of(objects: &'a ObjectGraph, id: ObjectId) -> Option<Self> {
        let record = objects.get(id)?;
        let is = |class| record.ty().is_a(class);
        let duration = float(record, "duration");
        let mut transform_track_count = int(record, "numberOfTransformTracks");
        let mut float_track_count = int(record, "numberOfFloatTracks");
        if is_hk5x(objects) {
            // Havok 5.1 files give the count here instead
            if transform_track_count <= 0 {
                transform_track_count = int(record, "numberOfTracks");
            }
            // The C# plays no float tracks of these
            float_track_count = 0;
        }
        let quantized =
            |data| Self::Quantized(QuantizedAnimation { duration, transform_track_count, float_track_count, data });
        Some(if is("hkaSplineCompressedAnimation") {
            Self::Spline(SplineAnimation {
                duration,
                transform_track_count,
                float_track_count,
                frame_count: int(record, "numFrames"),
                block_count: int(record, "numBlocks"),
                max_frames_per_block: int(record, "maxFramesPerBlock"),
                frame_duration: float(record, "frameDuration"),
                data: list(record, "data"),
                block_offsets: list(record, "blockOffsets"),
                float_block_offsets: list(record, "floatBlockOffsets"),
            })
        } else if is("hkaInterleavedUncompressedAnimation") || is("hkaInterleavedSkeletalAnimation") {
            Self::Interleaved(InterleavedAnimation {
                duration,
                transform_track_count,
                float_track_count,
                transforms: list(record, "transforms"),
                floats: if is_hk5x(objects) { &[] } else { list(record, "floats") },
            })
        } else if is("hkaQuantizedAnimation") {
            quantized(QuantizedData::Hk2014(list(record, "data")))
        } else if is("hkaWaveletSkeletalAnimation") {
            quantized(QuantizedData::Des(des::Layout::of(record, des::Codec::Wavelet, transform_track_count)?))
        } else if is("hkaDeltaCompressedSkeletalAnimation") {
            quantized(QuantizedData::Des(des::Layout::of(record, des::Codec::Delta, transform_track_count)?))
        } else {
            return None;
        })
    }

    /// In seconds.
    pub fn duration(&self) -> f32 {
        match self {
            Self::Spline(a) => a.duration,
            Self::Interleaved(a) => a.duration,
            Self::Quantized(a) => a.duration,
        }
    }

    /// As stored, so a damaged file may have a negative one.
    pub fn transform_track_count(&self) -> i32 {
        match self {
            Self::Spline(a) => a.transform_track_count,
            Self::Interleaved(a) => a.transform_track_count,
            Self::Quantized(a) => a.transform_track_count,
        }
    }

    /// As stored. Always 0 for Havok 5.x.
    pub fn float_track_count(&self) -> i32 {
        match self {
            Self::Spline(a) => a.float_track_count,
            Self::Interleaved(a) => a.float_track_count,
            Self::Quantized(a) => a.float_track_count,
        }
    }
}

/// hkaSplineCompressedAnimation. [`SplineBlocks`](crate::spline::SplineBlocks) decodes it for playback, and
/// [`layout::read`](crate::spline::layout::read) takes it apart as it is stored. The counts are as stored: they may be
/// negative in a damaged file.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SplineAnimation<'a> {
    pub duration: f32,
    pub transform_track_count: i32,
    pub float_track_count: i32,
    pub frame_count: i32,
    pub block_count: i32,
    /// Each block's last frame is the next one's first.
    pub max_frames_per_block: i32,
    pub frame_duration: f32,
    /// The compressed blocks, in the byte order of the file they were read from.
    pub data: &'a [u8],
    /// Where each block starts in the data.
    pub block_offsets: &'a [u32],
    /// Where each block's float tracks start, from the start of the block.
    pub float_block_offsets: &'a [u32],
}

/// hkaInterleavedUncompressedAnimation, or hkaInterleavedSkeletalAnimation in Havok 5.x.
#[derive(Debug, Clone, Copy)]
pub struct InterleavedAnimation<'a> {
    pub duration: f32,
    pub transform_track_count: i32,
    pub float_track_count: i32,
    transforms: &'a [Record],
    /// Frame by frame: a frame's value for a track is at frame * float tracks + track.
    pub floats: &'a [f32],
}

impl InterleavedAnimation<'_> {
    /// The number of transforms that are stored, which should be frames times tracks.
    pub fn transform_count(&self) -> usize {
        self.transforms.len()
    }

    /// Frame by frame: a frame's transform for a track is at frame * transform tracks + track.
    pub fn transforms(&self) -> impl ExactSizeIterator<Item = QsTransform> + '_ {
        self.transforms.iter().map(QsTransform::from_record)
    }
}

/// hkaQuantizedAnimation, or the delta and wavelet compressed clips of Havok 5.x.
#[derive(Debug, Clone, Copy)]
pub struct QuantizedAnimation<'a> {
    pub duration: f32,
    pub transform_track_count: i32,
    pub float_track_count: i32,
    data: QuantizedData<'a>,
}

#[derive(Debug, Clone, Copy)]
enum QuantizedData<'a> {
    Des(des::Layout<'a>),
    Hk2014(&'a [u8]),
}

impl QuantizedAnimation<'_> {
    /// The number of frames, the first at time 0 and the last at the end of the clip.
    pub fn pose_count(&self) -> Result<i32> {
        match &self.data {
            QuantizedData::Des(layout) => Ok(layout.poses),
            QuantizedData::Hk2014(data) => Ok(hk2014::Header::read(data)?.frames.into()),
        }
    }

    /// Every frame. hkaQuantizedAnimation leaves out the values that are as in the reference pose, which has to be
    /// given for each transform track. The clips of Havok 5.x don't ask for it.
    pub fn decode(&self, reference_pose: impl FnMut(usize) -> QsTransform) -> Result<Poses> {
        match &self.data {
            QuantizedData::Des(layout) => Ok(Poses { transforms: des::decode(layout)?, floats: Vec::new() }),
            QuantizedData::Hk2014(data) => hk2014::decode(data, reference_pose),
        }
    }
}

/// hkaDefaultAnimatedReferenceFrame: the root motion of a clip, by which the game moves the character rather than its
/// bones.
#[derive(Debug, Clone, Copy)]
pub struct ReferenceFrame<'a> {
    pub up: Vector4,
    pub forward: Vector4,
    pub duration: f32,
    /// Spread evenly over the duration, the first at 0 and the last at its end. x, y and z are the way from the start
    /// of the clip, w is the turn about `up` in radians.
    pub samples: &'a [Vector4],
}

impl<'a> ReferenceFrame<'a> {
    /// The object as a reference frame, or None if it is something else.
    pub fn of(objects: &'a ObjectGraph, id: ObjectId) -> Option<Self> {
        let record = object_of(objects, id, "hkaDefaultAnimatedReferenceFrame")?;
        Some(Self {
            up: record.vector4("up").unwrap_or_default(),
            forward: record.vector4("forward").unwrap_or_default(),
            duration: float(record, "duration"),
            samples: list(record, "referenceFrameSamples"),
        })
    }
}

/// The file's skeletons, in the order of its objects.
pub fn skeletons(objects: &ObjectGraph) -> impl Iterator<Item = Skeleton<'_>> {
    objects.iter().filter_map(|(id, _)| Skeleton::of(objects, id))
}

/// The file's bindings, in the order of its objects.
pub fn bindings(objects: &ObjectGraph) -> impl Iterator<Item = Binding<'_>> {
    objects.iter().filter_map(|(id, _)| Binding::of(objects, id))
}

/// The file's animations of the kinds that can be decoded, in the order of its objects.
pub fn animations(objects: &ObjectGraph) -> impl Iterator<Item = Animation<'_>> {
    objects.iter().filter_map(|(id, _)| Animation::of(objects, id))
}

/// The file's root motions, in the order of its objects.
pub fn reference_frames(objects: &ObjectGraph) -> impl Iterator<Item = ReferenceFrame<'_>> {
    objects.iter().filter_map(|(id, _)| ReferenceFrame::of(objects, id))
}

pub(crate) fn sdk(objects: &ObjectGraph) -> HavokSdk {
    HavokSdk::from_version_string(objects.registry().sdk_version())
}

fn is_hk5x(objects: &ObjectGraph) -> bool {
    sdk(objects) == HavokSdk::Hk5x
}

fn object_of<'a>(objects: &'a ObjectGraph, id: ObjectId, class: &str) -> Option<&'a Record> {
    objects.get(id).filter(|record| record.ty().is_a(class))
}

// The types of the fields come from the registry, so a field that can't be read as asked is one the SDK doesn't have

pub(crate) fn list<'a, T: Element>(record: &'a Record, field: &str) -> &'a [T] {
    record.list(field).unwrap_or_default()
}

/// Counts and positions are unsigned in some SDKs. The C# casts those to int.
pub(crate) fn int(record: &Record, field: &str) -> i32 {
    record.int::<i64>(field).unwrap_or_default() as i32
}

fn float(record: &Record, field: &str) -> f32 {
    record.f32(field).unwrap_or_default()
}

fn text<'a>(record: &'a Record, field: &str) -> Option<&'a str> {
    record.str(field).unwrap_or_default()
}
