//! Reads skeletons and clips from Havok files, whatever their container and SDK.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use sb_anim::spline::SplineBlocks;
use sb_anim::views::{self, Animation, Binding, Skeleton};
use sb_anim::QsTransform;
use sb_containers::{unwrap_dcx, ReadOptions};
use sb_contract::{AppError, ProjectType};
use sb_havok::file::{profile_for, read_compendium};
use sb_havok::{HavokCompendium, HavokContainer, HavokDocument, HavokFileInfo, HavokProfile, TagfileDialect};
use sb_io::Error;

use super::{BlendMode, Bone, Clip, FloatSlot, Frames, RootMotion, SkeletonData, TrackBinding};

/// Why a Havok file could not be read.
#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    /// A Havok version nothing here reads. The games have such files, such as the Havok 4.x clips of the test
    /// characters of Demon's Souls (c0100, c0200, c9xxx), so this isn't worth bothering the user with.
    #[error("{0}")]
    UnsupportedVersion(String),
    /// The file is damaged, or can't be decompressed.
    #[error(transparent)]
    Failed(#[from] Error),
}

impl From<ReadError> for AppError {
    fn from(error: ReadError) -> Self {
        match error {
            ReadError::UnsupportedVersion(message) => Self::unsupported(message),
            ReadError::Failed(error) => error.into(),
        }
    }
}

type Result<T, E = ReadError> = std::result::Result<T, E>;

/// One skeleton of a file with several, and the clip that moves it.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneTrack {
    pub skeleton: SkeletonData,
    /// Without its root motion. `None` when nothing moves the skeleton, or when its clip is of a kind nothing here
    /// decodes.
    pub clip: Option<Clip>,
}

/// Reads the skeletons and clips of a game's Havok files. The files can be inside a DCX.
#[derive(Debug, Clone, Copy)]
pub struct AnimationReader {
    profile: &'static HavokProfile,
    options: ReadOptions,
}

impl AnimationReader {
    /// Fails for [`ProjectType::Undefined`].
    pub fn new(game: ProjectType, options: ReadOptions) -> Result<Self> {
        let profile = HavokProfile::from_game(&game.to_string())
            .ok_or_else(|| ReadError::UnsupportedVersion(format!("{game} has no Havok profile.")))?;
        Ok(Self { profile, options })
    }

    /// Reads a binder's type compendium, for the files in the binder that refer to it.
    pub fn compendium(&self, data: &[u8]) -> Result<Arc<HavokCompendium>> {
        let data = self.unpack(data)?;
        let profile = version_of(self.profile, &HavokFileInfo::read(&data))?;
        dialect_of(profile)?;
        Ok(Arc::new(read_compendium(&data, self.profile)?))
    }

    /// The first skeleton of a file. `None` when it has none: the anibnd skeleton of c3290 in Dark Souls Remastered is
    /// an empty container.
    pub fn skeleton(&self, data: &[u8], compendium: Option<&Arc<HavokCompendium>>) -> Result<Option<SkeletonData>> {
        let document = self.document(data, compendium)?;
        let first = views::skeletons(&document.objects).next();
        Ok(first.map(|skeleton| skeleton_data(&skeleton)).transpose()?)
    }

    /// The skeleton with the most bones. A ragdoll file (the hkx of a chrbnd) also has the coarser skeleton of the
    /// ragdoll, and clips are made for the finer one.
    pub fn finest_skeleton(&self, data: &[u8]) -> Result<Option<SkeletonData>> {
        let document = self.document(data, None)?;
        let mut finest: Option<Skeleton> = None;
        for skeleton in views::skeletons(&document.objects) {
            if finest.is_none_or(|finest| skeleton.bone_count() > finest.bone_count()) {
                finest = Some(skeleton);
            }
        }
        Ok(finest.map(|skeleton| skeleton_data(&skeleton)).transpose()?)
    }

    /// Every skeleton of a file with the clip bound to it. A cutscene cut has one for each actor and camera, paired
    /// with their clips by the skeletons' names.
    pub fn scene(&self, data: &[u8], compendium: Option<&Arc<HavokCompendium>>) -> Result<Vec<SceneTrack>> {
        let document = self.document(data, compendium)?;
        let skeletons: Vec<_> = views::skeletons(&document.objects).collect();
        let bindings: Vec<_> = views::bindings(&document.objects).collect();
        let mut by_name = HashMap::new();
        for binding in &bindings {
            by_name.entry(binding.original_skeleton_name).or_insert(binding);
        }

        let clip_of = |skeleton: &Skeleton| {
            let binding = by_name.get(&skeleton.name).copied().or(match (&skeletons[..], &bindings[..]) {
                // A file with one of each needn't name the skeleton
                ([_], [binding]) => Some(binding),
                _ => None,
            })?;
            Some((binding, Animation::of(&document.objects, binding.animation?)?))
        };
        let clips: Vec<_> = skeletons.iter().map(clip_of).collect();
        let mut size = 0_usize;
        for (_, animation) in clips.iter().flatten() {
            size = size.saturating_add(decoded_size(animation)?);
        }
        if size > MAX_SCENE_SIZE {
            return Err(Error::invalid_data("The file's clips are larger than any cutscene needs.").into());
        }

        let track = |(skeleton, clip): (&Skeleton, Option<(&Binding, Animation)>)| {
            let skeleton = skeleton_data(skeleton)?;
            let clip = match clip {
                Some((binding, animation)) => {
                    build_clip(&animation, Some(binding), &skeleton, document.info.big_endian)?
                }
                None => None,
            };
            Ok(SceneTrack { skeleton, clip })
        };
        skeletons.iter().zip(clips).map(track).collect()
    }

    /// The clip of a file with one, for the skeleton it is bound to. `None` when the file has no clip of a kind that
    /// can be decoded.
    pub fn clip(
        &self,
        data: &[u8],
        compendium: Option<&Arc<HavokCompendium>>,
        skeleton: &SkeletonData,
    ) -> Result<Option<Clip>> {
        self.clip_of(&self.document(data, compendium)?, skeleton)
    }

    /// The [`clip`](Self::clip) of a file that is read already.
    pub fn clip_of(&self, document: &HavokDocument, skeleton: &SkeletonData) -> Result<Option<Clip>> {
        let binding = views::bindings(&document.objects).next();
        let rank = |animation: &Animation| match animation {
            Animation::Spline(_) => 0,
            Animation::Interleaved(_) => 1,
            Animation::Quantized(_) => 2,
        };
        let Some(animation) = views::animations(&document.objects).min_by_key(rank) else { return Ok(None) };
        let Some(mut clip) = build_clip(&animation, binding.as_ref(), skeleton, document.info.big_endian)? else {
            return Ok(None);
        };

        let motion = views::reference_frames(&document.objects).next();
        clip.root_motion = motion.filter(|motion| !motion.samples.is_empty()).map(|motion| {
            // The root motion spans the clip, so the clip's duration stands in if it gives none
            let duration = if motion.duration > 0.0 { motion.duration } else { clip.duration };
            RootMotion::new(motion.samples.to_vec(), duration, motion.up.xyz())
        });
        Ok(Some(clip))
    }

    /// A file with all its objects, compressed or not.
    pub fn document(&self, data: &[u8], compendium: Option<&Arc<HavokCompendium>>) -> Result<HavokDocument> {
        let data = self.unpack(data)?;
        let info = HavokFileInfo::read(&data);
        let profile = version_of(self.profile, &info)?;
        match info.container {
            HavokContainer::Packfile => {}
            HavokContainer::Tagfile => dialect_of(profile)?,
            _ => return Err(ReadError::UnsupportedVersion(format!("{info} can't be read as a document."))),
        }
        Ok(HavokDocument::read(&data, self.profile, compendium)?)
    }

    fn unpack<'a>(&self, data: &'a [u8]) -> Result<Cow<'a, [u8]>> {
        Ok(unwrap_dcx(data, &self.options)?.0)
    }
}

/// The most bytes the clips of a scene may take: a minute at 30 frames a second with 150 characters of 100 bones. A
/// small damaged file can have many large clips, or bind the same one to every skeleton.
const MAX_SCENE_SIZE: usize = 1 << 30;

/// The profile to read a file with. Reading fails with the same error, but there it can't be told from others.
fn version_of(game: &'static HavokProfile, info: &HavokFileInfo) -> Result<&'static HavokProfile> {
    profile_for(game, info).map_err(|error| ReadError::UnsupportedVersion(error.to_string()))
}

fn dialect_of(profile: &HavokProfile) -> Result<()> {
    match TagfileDialect::for_sdk(profile.sdk) {
        Some(_) => Ok(()),
        None => Err(ReadError::UnsupportedVersion(format!("{:?} has no tagfile format.", profile.sdk))),
    }
}

fn skeleton_data(skeleton: &Skeleton) -> sb_io::Result<SkeletonData> {
    let count = skeleton.bone_count();
    let bone = |index: usize| {
        Ok(Bone {
            name: skeleton.bone_name(index).unwrap_or_default().to_owned(),
            parent: usize::try_from(skeleton.parent(index)).ok().filter(|&parent| parent < count),
            reference_pose: skeleton.reference_pose(index).ok_or_else(|| {
                Error::invalid_data(format!("The skeleton has no reference pose for its bone {index}."))
            })?,
        })
    };
    let slot = |index: usize| FloatSlot {
        name: skeleton.float_slot_name(index).unwrap_or_default().to_owned(),
        reference: skeleton.reference_float(index),
    };
    Ok(SkeletonData {
        name: skeleton.name.unwrap_or_default().to_owned(),
        bones: (0..count).map(bone).collect::<sb_io::Result<_>>()?,
        float_slots: (0..skeleton.float_slot_count()).map(slot).collect(),
    })
}

fn build_clip(
    animation: &Animation,
    binding: Option<&Binding>,
    skeleton: &SkeletonData,
    big_endian: bool,
) -> sb_io::Result<Option<Clip>> {
    let binding = binding.map_or_else(TrackBinding::default, |binding| TrackBinding {
        bones: binding.transform_track_to_bone_indices,
        float_slots: binding.float_track_to_float_slot_indices,
        blend_mode: BlendMode::from_hint(binding.blend_hint),
    });
    let frames = match animation {
        Animation::Spline(spline) => {
            let blocks = SplineBlocks::read(spline, big_endian)?;
            return Ok(Some(Clip::from_spline(blocks, spline, &binding, skeleton)));
        }
        Animation::Interleaved(interleaved) => Frames {
            transforms: interleaved.transforms().collect(),
            floats: interleaved.floats.to_vec(),
            ..counts(animation)
        },
        Animation::Quantized(quantized) => {
            // hkaQuantizedAnimation leaves out what is as in the reference pose of the bone the track drives
            let poses = quantized.decode(|track| {
                let bone = if binding.bones.is_empty() {
                    Some(track)
                } else {
                    binding.bones.get(track).and_then(|&bone| usize::try_from(bone).ok())
                };
                bone.and_then(|bone| skeleton.bones.get(bone)).map_or(QsTransform::IDENTITY, |b| b.reference_pose)
            })?;
            Frames { transforms: poses.transforms, floats: poses.floats, ..counts(animation) }
        }
    };
    Ok(Clip::from_frames(frames, animation.duration(), &binding, skeleton))
}

fn counts(animation: &Animation) -> Frames {
    Frames {
        track_count: animation.transform_track_count().max(0) as usize,
        float_track_count: animation.float_track_count().max(0) as usize,
        ..Frames::default()
    }
}

/// About how many bytes a clip takes, at most.
fn decoded_size(animation: &Animation) -> sb_io::Result<usize> {
    let size = |transforms: usize, floats: usize| {
        transforms.saturating_mul(size_of::<QsTransform>()).saturating_add(floats.saturating_mul(4))
    };
    Ok(match animation {
        // A track without data has 4 bytes in the file, and its three parts take up to 80 here
        Animation::Spline(spline) => spline.data.len().saturating_mul(20),
        Animation::Interleaved(interleaved) => size(interleaved.transform_count(), interleaved.floats.len()),
        Animation::Quantized(quantized) => {
            let frames = quantized.pose_count()?.max(0) as usize;
            let Frames { track_count, float_track_count, .. } = counts(animation);
            // sb-anim decodes no larger ones, but the counts of a damaged file can be anything
            frames.saturating_mul(size(track_count, float_track_count)).min(256 << 20)
        }
    })
}
