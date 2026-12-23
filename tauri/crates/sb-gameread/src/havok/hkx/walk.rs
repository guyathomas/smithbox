use sb_io::encoding::decode_ascii;

use super::curves::Curves;
use super::{text, Effort, HkxObjects, Item};
use crate::text::{decimals, float};
use crate::{GameFile, GameReadReport, ReadError};

/// Follows skeletons and animations the way the game does.
pub(super) struct Walk<'a, 'r> {
    file: GameFile<'a>,
    report: &'r mut GameReadReport,
    objects: &'r dyn HkxObjects<'a>,
    effort: Effort,
    /// Size of hkReferencedObject
    base: i32,
    /// Where the objects start
    data: i64,
    is_animation: bool,
    is_skeleton: bool,
}

// Native layouts of the game's own classes: it reads a file in place, so its offsets are these. They are the same in every
// Havok version so far, but for the size of the class they all start with.
const VARIANT_SIZE: i32 = 0x18;
const VARIANT_CLASS: i32 = 0x08;
const VARIANT_OBJECT: i32 = 0x10;
const FRAME_DURATION: i32 = 0x40;
const FRAME_SAMPLES: i32 = 0x48;

/// The fields of the classes behind hkReferencedObject, from its end.
mod field {
    pub const CONTAINER_SKELETONS: i32 = 0;
    pub const CONTAINER_ANIMATIONS: i32 = 0x10;
    pub const CONTAINER_BINDINGS: i32 = 0x20;
    pub const SKELETON_PARENTS: i32 = 0x08;
    pub const SKELETON_BONES: i32 = 0x18;
    pub const SKELETON_POSE: i32 = 0x28;
    pub const ANIM_TYPE: i32 = 0;
    pub const ANIM_DURATION: i32 = 0x04;
    pub const ANIM_TRACKS: i32 = 0x08;
    pub const ANIM_FLOATS: i32 = 0x0C;
    pub const ANIM_MOTION: i32 = 0x10;
    pub const BINDING_ANIMATION: i32 = 0x08;
    pub const BINDING_BONES: i32 = 0x10;
    pub const BINDING_FLOAT_SLOTS: i32 = 0x20;
    pub const SPLINE_FRAMES: i32 = 0x28;
    pub const SPLINE_BLOCKS: i32 = 0x2C;
    pub const SPLINE_MAX_FRAMES: i32 = 0x30;
    pub const SPLINE_MASK_SIZE: i32 = 0x34;
    pub const SPLINE_BLOCK_INVERSE: i32 = 0x3C;
    pub const SPLINE_FRAME_DURATION: i32 = 0x40;
    pub const SPLINE_BLOCK_OFFSETS: i32 = 0x48;
    pub const SPLINE_FLOAT_OFFSETS: i32 = 0x58;
    pub const SPLINE_DATA: i32 = 0x88;
    pub const INTERLEAVED_TRANSFORMS: i32 = 0x28;
    pub const INTERLEAVED_FLOATS: i32 = 0x38;
}

/// An animation that a binding names.
#[derive(Clone, Copy)]
struct Animation<'a> {
    item: Item<'a>,
    tracks: i32,
    floats: i32,
    duration: f32,
}

impl<'a, 'r> Walk<'a, 'r> {
    pub fn new(
        file: GameFile<'a>,
        report: &'r mut GameReadReport,
        objects: &'r dyn HkxObjects<'a>,
        is_animation: bool,
        is_skeleton: bool,
    ) -> Self {
        let base = report.game.havok.build().base_size;
        let data = objects.start();
        Self { file, report, objects, effort: Effort::default(), base, data, is_animation, is_skeleton }
    }

    pub fn run(&mut self) -> Result<(), ReadError> {
        let root = self.objects.root();
        if root.class != b"hkRootLevelContainer" {
            // 14012F760: another root gives null, which 1401B4CE0 and 1401B5494 use without a check
            if self.is_animation || self.is_skeleton {
                self.report.fatal(
                    "HKX-Root",
                    self.objects.root_at(),
                    format!(
                        "The first object is a {}, not an hkRootLevelContainer. The game drops the file and crashes on the \
                         missing animation.",
                        decode_ascii(root.class)
                    ),
                );
            }
            return Ok(());
        }
        let Some(container) = self.container(root)? else {
            self.no_container();
            return Ok(());
        };

        let skeletons = self.list(container, field::CONTAINER_SKELETONS, 8)?;
        let animations = self.list(container, field::CONTAINER_ANIMATIONS, 8)?;
        let bindings = self.list(container, field::CONTAINER_BINDINGS, 8)?;

        // 1401B53A0: skeletons[0], or no skeleton at all
        if self.is_skeleton && skeletons.count == 0 {
            self.report.wrong(
                "HKX-NoSkeleton",
                self.place(container, field::CONTAINER_SKELETONS),
                "The skeleton file has no skeleton in it, so the character has no animation at all.",
            );
        }
        if skeletons.count > 0 {
            if let Some(skeleton) = self.object(skeletons, 0)? {
                self.skeleton(skeleton)?;
            }
        }

        if self.is_animation {
            self.first_animation(container, animations, bindings)?;
        }
        for index in 0..bindings.count {
            if let Some(binding) = self.object(bindings, index)? {
                self.binding(binding)?;
            } else if self.is_animation && index == 0 {
                self.report.fatal(
                    "HKX-NoBinding",
                    self.data + i64::from(bindings.offset),
                    "The first binding of the container is empty. The game crashes on it.",
                );
            }
        }
        Ok(())
    }

    fn no_container(&mut self) {
        let game = self.report.game;
        if self.is_skeleton {
            self.report.fatal(
                "HKX-NoContainer",
                self.data,
                "The file has no hkaAnimationContainer. The game crashes looking for the skeleton (1401B5494).",
            );
        } else if self.is_animation && (game.havok.build().packfile || game.first_generation) {
            // DS3 1408275E0, DSR 140440DF1
            self.report.fatal(
                "HKX-NoContainer",
                self.data,
                "The file has no hkaAnimationContainer. The game uses it without looking and crashes.",
            );
        } else if self.is_animation {
            self.report.wrong(
                "HKX-NoContainer",
                self.data,
                "The file has no hkaAnimationContainer, so the animation doesn't exist for the game.",
            );
        }
    }

    /// Whether the container has what the game plays of an animation file.
    fn first_animation(&mut self, container: Item, animations: Item<'a>, bindings: Item<'a>) -> Result<(), ReadError> {
        // 1401B4CE0 calls a function of animations[0] without a null check
        if animations.count == 0 {
            self.report.wrong(
                "HKX-NoAnimation",
                self.place(container, field::CONTAINER_ANIMATIONS),
                "The animation container lists no animation. The game marks the file as broken.",
            );
        } else if self.object(animations, 0)?.is_none() {
            self.report.fatal(
                "HKX-NoAnimation",
                self.data + i64::from(animations.offset),
                "The first animation of the container is empty. The game crashes on it.",
            );
        }

        // Only bindings[0] is a clip. 1401B3EA0 (binders split in _divNN) takes it without looking at the count.
        let at = self.place(container, field::CONTAINER_BINDINGS);
        if bindings.count == 0 {
            self.report.fatal(
                "HKX-NoBinding",
                at,
                "The animation container has no binding. The game doesn't find the animation, or crashes if it is in a split \
                 (_div) binder.",
            );
        } else if bindings.count > 1 {
            self.report.notice(
                "HKX-ExtraBindings",
                at,
                format!("The file has {} bindings. The game only plays the first.", bindings.count),
            );
        }
        Ok(())
    }

    // ---- following pointers ---------------------------------------------------------------------------------

    /// The position of a field in the file.
    fn place(&self, item: Item, field: i32) -> i64 {
        self.data + i64::from(item.offset) + i64::from(self.base + field)
    }

    fn follow(&mut self, at: i32) -> Result<Option<Item<'a>>, ReadError> {
        self.objects.follow(at, self.report)
    }

    /// The object that a field names.
    fn field(&mut self, item: Item, field: i32) -> Result<Option<Item<'a>>, ReadError> {
        self.follow(item.offset.wrapping_add(self.base + field))
    }

    /// The list in a field.
    fn list(&mut self, item: Item, field: i32, size: i32) -> Result<Item<'a>, ReadError> {
        self.objects.array(item.offset.wrapping_add(self.base + field), size, self.report)
    }

    /// The object that one pointer of a list names.
    fn object(&mut self, pointers: Item, index: i32) -> Result<Option<Item<'a>>, ReadError> {
        self.follow(pointers.offset.wrapping_add(index.wrapping_mul(8)))
    }

    // 141696F60: the first variant of that class, by the object's own type or else by the class name written there
    fn container(&mut self, root: Item) -> Result<Option<Item<'a>>, ReadError> {
        const CONTAINER: &[u8] = b"hkaAnimationContainer";
        let variants = self.objects.array(root.offset, VARIANT_SIZE, self.report)?;
        for index in 0..variants.count {
            let at = variants.offset.wrapping_add(index.wrapping_mul(VARIANT_SIZE));
            let Some(object) = self.follow(at.wrapping_add(VARIANT_OBJECT))? else { continue };
            if object.class == CONTAINER {
                return Ok(Some(object));
            }
            if !object.class.is_empty() {
                continue;
            }
            if let Some(name) = self.follow(at.wrapping_add(VARIANT_CLASS))? {
                if text(self.file, self.data + i64::from(name.offset), &mut self.effort)? == CONTAINER {
                    return Ok(Some(object));
                }
            }
        }
        Ok(None)
    }

    // ---- skeleton -------------------------------------------------------------------------------------------

    fn skeleton(&mut self, skeleton: Item) -> Result<(), ReadError> {
        let bones = self.list(skeleton, field::SKELETON_BONES, 0x10)?;
        let parents = self.list(skeleton, field::SKELETON_PARENTS, 2)?;
        let pose = self.list(skeleton, field::SKELETON_POSE, 0x30)?;

        // 1417B80E0 writes to bones[0] whatever the count is
        if bones.count == 0 {
            self.report.fatal(
                "HKX-SkeletonBones",
                self.place(skeleton, field::SKELETON_BONES),
                "The skeleton has no bones. The game writes to the first one anyway and crashes.",
            );
            return Ok(());
        }

        // 1417B80E0 loops over the bones and reads a parent for each, without looking at the parent count
        if parents.count < bones.count {
            self.report.fatal(
                "HKX-SkeletonParents",
                self.place(skeleton, field::SKELETON_PARENTS),
                format!(
                    "The skeleton has {} bones but {} parent indices. The game reads one for every bone.",
                    bones.count, parents.count
                ),
            );
        }

        // 141656580 copies 0x30 bytes a bone, again by the bone count only, with aligned reads
        if pose.count < bones.count {
            self.report.fatal(
                "HKX-SkeletonPose",
                self.place(skeleton, field::SKELETON_POSE),
                format!(
                    "The skeleton has {} bones but {} rest transforms. The game reads one for every bone.",
                    bones.count, pose.count
                ),
            );
        }
        self.aligned(pose, "The skeleton's rest pose");

        for bone in 0..parents.count.min(bones.count) {
            let at = self.data + i64::from(parents.offset) + i64::from(bone) * 2;
            let parent = self.file.i16(at)?;
            if i32::from(parent) >= bone {
                self.report.notice(
                    "HKX-SkeletonOrder",
                    at,
                    format!(
                        "Bone {bone} comes before its parent {parent}. In the game's own skeletons parents always come first."
                    ),
                );
            }
        }
        Ok(())
    }

    /// Data read with movaps, which crashes when it isn't on a 16-byte boundary.
    fn aligned(&mut self, item: Item, what: &str) {
        let at = self.data + i64::from(item.offset);
        if item.count > 0 && at % 16 != 0 {
            self.report.fatal(
                "HKX-Align",
                at,
                format!("{what} doesn't start on a multiple of 16 bytes. The game crashes when it reads it."),
            );
        }
    }

    // ---- animation ------------------------------------------------------------------------------------------

    fn binding(&mut self, binding: Item) -> Result<(), ReadError> {
        let Some(item) = self.field(binding, field::BINDING_ANIMATION)? else {
            // 1403C4AC8, 141659F50
            self.report.fatal(
                "HKX-BindingAnimation",
                self.place(binding, field::BINDING_ANIMATION),
                "The binding has no animation. The game crashes when it plays it.",
            );
            return Ok(());
        };

        let tracks = self.file.i32(self.place(item, field::ANIM_TRACKS))?;
        let floats = self.file.i32(self.place(item, field::ANIM_FLOATS))?;
        self.track_map(binding, tracks, floats)?;

        let duration = self.file.f32(self.place(item, field::ANIM_DURATION))?;
        if !duration.is_finite() || duration < 0.0 {
            self.report.wrong(
                "HKX-Duration",
                self.place(item, field::ANIM_DURATION),
                format!(
                    "The animation's length is {} seconds, so the game can't tell which frame to show.",
                    float(duration)
                ),
            );
        }

        // 1416584A0, 14165A704: 4 means quantized, whatever the class is
        if self.file.i32(self.place(item, field::ANIM_TYPE))? == 4 && item.class != b"hkaQuantizedAnimation" {
            self.report.fatal(
                "HKX-AnimationType",
                self.place(item, field::ANIM_TYPE),
                format!(
                    "The animation is marked as quantized (4), but it is a {}. The game reads its data as something it is not.",
                    decode_ascii(item.class)
                ),
            );
        }

        let animation = Animation { item, tracks, floats, duration };
        if tracks < 0 || floats < 0 {
            self.report.fatal(
                "HKX-Tracks",
                self.place(item, field::ANIM_TRACKS),
                format!("The animation has {tracks} bone tracks and {floats} float tracks."),
            );
        } else if item.class == b"hkaSplineCompressedAnimation" {
            self.spline(animation)?;
        } else if item.class == b"hkaInterleavedUncompressedAnimation" {
            self.interleaved(animation)?;
        }

        match self.field(item, field::ANIM_MOTION)? {
            Some(motion) if motion.class == b"hkaDefaultAnimatedReferenceFrame" => self.root_motion(motion, duration),
            _ => Ok(()),
        }
    }

    // 14166FC10, 14166F650: the map is read by track number up to the animation's track count.
    // No map at all means track N is bone N. A bone number outside the skeleton is skipped.
    fn track_map(&mut self, binding: Item, tracks: i32, floats: i32) -> Result<(), ReadError> {
        let bones = self.list(binding, field::BINDING_BONES, 2)?;
        let slots = self.list(binding, field::BINDING_FLOAT_SLOTS, 2)?;
        if bones.count > 0 && bones.count < tracks {
            self.report.wrong(
                "HKX-TrackMap",
                self.place(binding, field::BINDING_BONES),
                format!(
                    "The animation has {tracks} bone tracks, but its binding names a bone for {}. The other tracks move random \
                     bones.",
                    bones.count
                ),
            );
        }
        if slots.count > 0 && slots.count < floats {
            self.report.wrong(
                "HKX-TrackMap",
                self.place(binding, field::BINDING_FLOAT_SLOTS),
                format!(
                    "The animation has {floats} float tracks, but its binding names a slot for {}. The other tracks go to \
                     random slots.",
                    slots.count
                ),
            );
        }
        Ok(())
    }

    // 14167B8D0
    fn root_motion(&mut self, motion: Item, animation_duration: f32) -> Result<(), ReadError> {
        let samples = self.objects.array(motion.offset.wrapping_add(FRAME_SAMPLES), 0x10, self.report)?;
        let start = self.data + i64::from(motion.offset);
        let duration = self.file.f32(start + i64::from(FRAME_DURATION))?;
        let at = start + i64::from(FRAME_SAMPLES);
        if samples.count == 0 {
            self.report.fatal(
                "HKX-RootMotion",
                at,
                "The root motion has no samples. The game reads one anyway and crashes.",
            );
        } else if samples.count == 1 && duration > 0.0 {
            // sample = time / (duration / 0)
            self.report.fatal(
                "HKX-RootMotion",
                at,
                "The root motion has a single sample over a length of time. The game divides by zero and reads far outside the \
                 file. Use at least two samples.",
            );
        }
        self.aligned(samples, "The root motion");
        if samples.count > 0 {
            self.aligned(motion, "The root motion object");
        }

        // Past its own length the last sample is held
        if (duration - animation_duration).abs() > 0.001 + animation_duration * 0.001 {
            self.report.notice(
                "HKX-RootMotionLength",
                start + i64::from(FRAME_DURATION),
                format!(
                    "The root motion is {} s long and the animation {} s. The game spreads the samples over the root motion's \
                     own length.",
                    decimals(duration, 3),
                    decimals(animation_duration, 3)
                ),
            );
        }
        for index in 0..samples.count.wrapping_mul(4) {
            let at = self.data + i64::from(samples.offset) + i64::from(index) * 4;
            self.effort.spend(4)?;
            if !self.file.f32(at)?.is_finite() {
                self.report.wrong(
                    "HKX-RootMotionValue",
                    at,
                    format!(
                        "Root motion sample {} is not a number, which would move the character nowhere sensible.",
                        index / 4
                    ),
                );
                break;
            }
        }
        Ok(())
    }

    // 14167BB80 (frame count), 14167BBC0, 14167C000
    fn interleaved(&mut self, animation: Animation) -> Result<(), ReadError> {
        let Animation { item, tracks, floats, .. } = animation;
        let transforms = self.list(item, field::INTERLEAVED_TRANSFORMS, 0x30)?;
        let values = self.list(item, field::INTERLEAVED_FLOATS, 4)?;
        let at = self.place(item, field::INTERLEAVED_TRANSFORMS);
        if tracks == 0 && floats == 0 {
            self.report.fatal(
                "HKX-Frames",
                at,
                "The animation has no tracks at all. The game divides by zero counting its frames and crashes.",
            );
            return Ok(());
        }

        let frames = if tracks > 0 { transforms.count / tracks } else { values.count / floats };
        if frames < 1 {
            self.report.fatal("HKX-Frames", at, "The animation has no frames. The game reads one anyway and crashes.");
        } else if tracks > 0 && transforms.count % tracks != 0 {
            self.report.wrong(
                "HKX-Frames",
                at,
                format!(
                    "The animation has {} transforms for {tracks} bone tracks, which is not a whole number of frames. The rest \
                     is ignored.",
                    transforms.count
                ),
            );
        }
        if i64::from(frames) * i64::from(floats) > i64::from(values.count) {
            self.report.fatal(
                "HKX-Frames",
                self.place(item, field::INTERLEAVED_FLOATS),
                format!(
                    "The animation has {frames} frames of {floats} float tracks, but only {} values. The game reads past them.",
                    values.count
                ),
            );
        }
        self.aligned(transforms, "The animation's transforms");
        Ok(())
    }

    // ---- spline compressed ------------------------------------------------------------------------------------

    // 1416756B0 (transforms and floats), 1416751B0, 141674F00
    fn spline(&mut self, animation: Animation) -> Result<(), ReadError> {
        let Animation { item, tracks, floats, .. } = animation;
        let frames = self.file.i32(self.place(item, field::SPLINE_FRAMES))?;
        let blocks = self.file.i32(self.place(item, field::SPLINE_BLOCKS))?;
        let max_frames = self.file.i32(self.place(item, field::SPLINE_MAX_FRAMES))?;
        let mask_size = self.file.i32(self.place(item, field::SPLINE_MASK_SIZE))?;
        let frame_duration = self.file.f32(self.place(item, field::SPLINE_FRAME_DURATION))?;
        let offsets = self.list(item, field::SPLINE_BLOCK_OFFSETS, 4)?;
        let float_offsets = self.list(item, field::SPLINE_FLOAT_OFFSETS, 4)?;
        let bytes = self.list(item, field::SPLINE_DATA, 1)?;

        if frames < 1 {
            self.report.fatal(
                "HKX-Frames",
                self.place(item, field::SPLINE_FRAMES),
                format!("The animation says it has {frames} frames."),
            );
        }
        self.block_frames(item, frames, blocks, max_frames);

        if blocks < 1 || offsets.count < blocks {
            self.report.fatal(
                "HKX-BlockOffsets",
                self.place(item, field::SPLINE_BLOCK_OFFSETS),
                format!(
                    "The animation says it has {blocks} blocks, and has {} block offsets. The game reads outside the list.",
                    offsets.count
                ),
            );
            return Ok(());
        }
        // 141675B7B..141675BA1 reads the float offset of the block even when there are no float tracks
        if float_offsets.count < blocks {
            self.report.fatal(
                "HKX-BlockOffsets",
                self.place(item, field::SPLINE_FLOAT_OFFSETS),
                format!(
                    "The animation has {blocks} blocks but {} float block offsets. The game reads one for each block even \
                     without float tracks, and crashes.",
                    float_offsets.count
                ),
            );
            return Ok(());
        }

        self.spline_timing(animation, frames, max_frames, frame_duration)?;

        let headers = i64::from(tracks) * 4 + i64::from(floats);
        if i64::from(mask_size) < headers {
            self.report.wrong(
                "HKX-MaskSize",
                self.place(item, field::SPLINE_MASK_SIZE),
                format!(
                    "The curve data is said to start {mask_size} bytes into each block, but the {tracks} bone and {floats} \
                     float track headers take {headers}. The game reads headers as curves."
                ),
            );
            return Ok(());
        }

        let origin = self.data + i64::from(bytes.offset);
        let size = i64::from(bytes.count);
        for block in 0..blocks {
            self.effort.spend(16)?;
            let at = self.data + i64::from(offsets.offset) + i64::from(block) * 4;
            let start = i64::from(self.file.u32(at)?);
            let end = if block + 1 < offsets.count { size.min(self.file.u32(at + 4)?.into()) } else { size };
            if start + i64::from(mask_size) > size {
                self.report.fatal(
                    "HKX-BlockData",
                    at,
                    format!("Block {block} starts at 0x{start:X}, but there are only 0x{size:X} bytes of data."),
                );
                return Ok(());
            }

            let float_start = self.file.u32(self.data + i64::from(float_offsets.offset) + i64::from(block) * 4)?.into();
            let curves = Curves { file: self.file, report: self.report, effort: &mut self.effort, origin, size, block };
            if !curves.read(start..end, tracks, floats, mask_size, float_start)? {
                return Ok(());
            }
        }
        Ok(())
    }

    // block = frame / (maxFramesPerBlock - 1)
    fn block_frames(&mut self, item: Item, frames: i32, blocks: i32, max_frames: i32) {
        let at = self.place(item, field::SPLINE_MAX_FRAMES);
        if max_frames == 1 {
            self.report.fatal(
                "HKX-BlockFrames",
                at,
                "The blocks hold 1 frame at most. The game divides by that minus 1, which is zero, and crashes.",
            );
        } else if !(1..=256).contains(&max_frames) {
            // The time in a block is a byte
            self.report.wrong(
                "HKX-BlockFrames",
                at,
                format!(
                    "The blocks hold up to {max_frames} frames. The game counts the frames of a block in one byte, so only 2 to \
                     256 work."
                ),
            );
        } else if i64::from(blocks) * i64::from(max_frames - 1) < i64::from(frames.wrapping_sub(1)) {
            self.report.wrong(
                "HKX-BlockFrames",
                self.place(item, field::SPLINE_BLOCKS),
                format!(
                    "{blocks} blocks of {max_frames} frames are too few for {frames} frames. The end of the animation is read \
                     from the wrong part of the last block."
                ),
            );
        }
    }

    fn spline_timing(
        &mut self,
        animation: Animation,
        frames: i32,
        max_frames: i32,
        frame_duration: f32,
    ) -> Result<(), ReadError> {
        let Animation { item, duration, .. } = animation;
        // time in block = frame * frameDuration, then knot = time * blockInverseDuration * (maxFramesPerBlock - 1)
        let at = self.place(item, field::SPLINE_BLOCK_INVERSE);
        let step = frame_duration * self.file.f32(at)? * max_frames.wrapping_sub(1) as f32;
        if max_frames > 1 && (!step.is_finite() || (step - 1.0).abs() > 0.01) {
            self.report.wrong(
                "HKX-BlockTiming",
                at,
                format!(
                    "One frame moves {} knots through the curves instead of 1: the frame duration, inverse block duration and \
                     frames per block don't fit together, so the animation plays the wrong moments.",
                    decimals(step, 3)
                ),
            );
        }
        // The frame shown is time / duration * (frames - 1), so a wrong duration only changes the speed
        let whole = frames.wrapping_sub(1) as f32 * frame_duration;
        if frames > 1 && duration.is_finite() && (duration - whole).abs() > 0.5 * frame_duration.abs() + 0.001 {
            self.report.notice(
                "HKX-Duration",
                self.place(item, field::ANIM_DURATION),
                format!(
                    "The animation is {} s long, but its {frames} frames of {} s make {} s. The game spreads the frames over the \
                     length.",
                    decimals(duration, 3),
                    decimals(frame_duration, 4),
                    decimals(whole, 3)
                ),
            );
        }
        Ok(())
    }
}
