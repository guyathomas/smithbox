//! Offsets of bones that are kept under a name, for any clip of the character (`AnimationPoseLibraryTool.cs`). They are in
//! `Poses.json` beside the work on the clips, by the names of the bones, and the C# program uses the same file.

use std::collections::BTreeSet;

use sb_clip::editable::{BoneOffset, KeyTrack, OffsetKey};
use sb_contract::event::ViewChange;
use sb_contract::{AppError, Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_io::{Quaternion, Vector3};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{VfsPath, WriteOptions};
use sb_settings::settings::json;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::some;
use crate::bank::{edit_clip, opened};
use crate::keying::clipboard::{copied, Clipboard, Copied, CopiedOffsets, ROOT_NAME};
use crate::keying::{bones_by_name, edits::current, emit, last_frame, Tracks};
use crate::work::WorkFolder;

pub(super) fn register(r: &mut Registry) {
    r.query("animation/poses", poses);
    r.edit("animation/poses/edit", edit);
    r.edit("animation/poses/apply", apply);
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "FindAnimationPoses")]
struct FindPoses {
    filter: String,
    exact: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationPoses")]
struct Poses {
    /// How many there are without the filter.
    count: usize,
    poses: Vec<Pose>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationPose")]
struct Pose {
    /// Its place in the file.
    pose: usize,
    name: String,
    /// The clip.
    from: String,
    frame: i32,
    count: usize,
    /// The first of its bones.
    bones: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all(serialize = "PascalCase", deserialize = "PascalCase"), default)]
struct PosesFile {
    version: i32,
    poses: Vec<StoredPose>,
}

impl Default for PosesFile {
    fn default() -> Self {
        Self { version: 1, poses: Vec::new() }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all(serialize = "PascalCase", deserialize = "PascalCase"), default)]
struct StoredPose {
    name: String,
    from: String,
    frame: i32,
    offsets: Vec<StoredOffset>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all(serialize = "PascalCase", deserialize = "PascalCase"), default)]
struct StoredOffset {
    bone: String,
    rotation: Vec<f32>,
    translation: Vec<f32>,
}

impl From<&Copied> for StoredOffset {
    fn from(copied: &Copied) -> Self {
        let BoneOffset { rotation: Quaternion { x, y, z, w }, translation } = copied.key.offset;
        let translation = vec![translation.x, translation.y, translation.z];
        Self { bone: copied.bone.clone(), rotation: vec![x, y, z, w], translation }
    }
}

impl StoredOffset {
    /// What is missing changes nothing.
    fn offset(&self) -> BoneOffset {
        let rotation = match self.rotation[..] {
            [x, y, z, w, ..] => Quaternion { x, y, z, w }.normalize(),
            _ => Quaternion::IDENTITY,
        };
        let translation = match self.translation[..] {
            [x, y, z, ..] => Vector3 { x, y, z },
            _ => Vector3::ZERO,
        };
        BoneOffset { rotation, translation }
    }
}

fn path(project: &Project) -> Result<VfsPath> {
    WorkFolder::new(&opened(project)?.character.set)?.path().join("Poses.json")
}

/// None when the file can't be read, which is in the log.
fn read(project: &Project) -> Result<Vec<StoredPose>> {
    let (words, path) = (&opened(project)?.character.format.words, path(project)?);
    let files = &project.parts.get::<ProjectModel>()?.files;
    let read = || match files.project().try_read(&path)? {
        Some(data) => json::from_str::<Option<PosesFile>>(&json::decode(&data)),
        None => Ok(None),
    };
    let file = read().unwrap_or_else(|error| {
        tracing::warn!(details = %error, "{}", words.format("ANIM_Poses_Read_Failed", &[&path.as_str()]));
        None
    });
    Ok(file.unwrap_or_default().poses)
}

fn write(project: &Project, poses: Vec<StoredPose>) -> Result<()> {
    let path = path(project)?;
    let write = || {
        let text = json::to_string(&PosesFile { poses, ..PosesFile::default() }, json::Encoder::Default)?;
        project.parts.get::<ProjectModel>()?.files.write(&path, text.as_bytes(), &WriteOptions::NO_COPIES)
    };
    let words = &opened(project)?.character.format.words;
    write().map_err(|error| {
        let message = words.format("ANIM_Poses_Write_Failed", &[&path.as_str()]);
        AppError { message, ..error.clone().with_details(error.to_string()) }
    })
}

fn poses(project: &Project, args: FindPoses) -> Result<Poses> {
    let all = read(project)?;
    let filter = Filter::parse(&args.filter, args.exact);
    let count = all.len();
    let found = all
        .into_iter()
        .enumerate()
        .filter(|(_, pose)| args.filter.is_empty() || filter.matches(&Candidate::new(&pose.name).alias(&pose.from)));
    let pose = |(at, pose): (usize, StoredPose)| {
        let bones: Vec<_> = pose.offsets.iter().map(|offset| offset.bone.clone()).collect();
        let bones = some(&bones, 12);
        Pose { pose: at, count: pose.offsets.len(), name: pose.name, from: pose.from, frame: pose.frame, bones }
    };
    Ok(Poses { count, poses: found.map(pose).collect() })
}

/// None of these is a step: undo is for the clips.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "AnimationPoseEdit")]
#[serde(tag = "kind")]
enum PoseEdit {
    /// Puts one behind the others.
    Save {
        name: String,
        what: PoseOf,
    },
    /// Takes the offsets of the selected bones in a frame instead.
    Update {
        pose: usize,
        clip: u32,
        frame: i32,
    },
    Rename {
        pose: usize,
        name: String,
    },
    Delete {
        pose: usize,
    },
    /// Copies its offsets, for the Bones and the Batch tool.
    Copy {
        pose: usize,
    },
}

/// The offsets that a pose is made of.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "AnimationPoseOf")]
#[serde(tag = "kind")]
enum PoseOf {
    /// Those of the selected bones in a frame.
    Selected { clip: u32, frame: i32 },
    /// Those of all bones with keys.
    Keyed { clip: u32, frame: i32 },
    /// The copied ones.
    Copied,
}

fn capture(project: &mut Project, name: String, what: PoseOf) -> Result<StoredPose> {
    let (id, frame) = match what {
        PoseOf::Copied => {
            let copied = project.parts.get::<Clipboard>().ok().and_then(|clipboard| clipboard.offsets.as_ref());
            let words = &opened(project)?.character.format.words;
            let copied = copied.ok_or_else(|| AppError::invalid(words.get("ANIM_Clipboard_Empty")))?;
            let offsets = copied.offsets.iter().map(Into::into).collect();
            return Ok(StoredPose { name, from: copied.from.clone(), frame: copied.frame, offsets });
        }
        PoseOf::Selected { clip, frame } | PoseOf::Keyed { clip, frame } => (clip, frame),
    };
    let clip = current(project, id)?;
    let open = opened(project)?;
    let tracks = Tracks::new(open, &clip);
    let which: BTreeSet<_> = match what {
        PoseOf::Keyed { .. } => clip.active().keys.keys().copied().collect(),
        _ => tracks.selected(project).into_iter().collect(),
    };
    let has_name = |track: &KeyTrack| match track {
        KeyTrack::Root => true,
        KeyTrack::Bone(track) => clip.bone_of(*track).is_some(),
    };
    let offset = |track: KeyTrack| {
        let key = OffsetKey { frame, offset: clip.offset_at(track, frame as f32), ease: None };
        (&copied(&tracks, track, key)).into()
    };
    let offsets: Vec<_> = which.into_iter().filter(has_name).map(offset).collect();
    if offsets.is_empty() {
        return Err(AppError::invalid("No bones are selected that the clip moves"));
    }
    Ok(StoredPose { name, from: open.source(id)?.name.clone(), frame, offsets })
}

fn edit(project: &mut Project, edit: PoseEdit) -> Result<()> {
    let mut poses = read(project)?;
    let gone = || AppError::not_found("The pose isn't there any more");
    let named = |name: String| {
        let name = name.trim().to_owned();
        (!name.is_empty()).then_some(name).ok_or_else(|| AppError::invalid("A pose needs a name"))
    };
    let words = opened(project)?.character.format.words.clone();
    let mut said = None;
    match edit {
        PoseEdit::Save { name, what } => {
            let pose = capture(project, named(name)?, what)?;
            said = Some(words.format("ANIM_Poses_Saved", &[&pose.name, &pose.offsets.len()]));
            poses.push(pose);
        }
        PoseEdit::Update { pose, clip, frame } => {
            let now = poses.get_mut(pose).ok_or_else(gone)?;
            *now = capture(project, now.name.clone(), PoseOf::Selected { clip, frame })?;
        }
        PoseEdit::Rename { pose, name } => poses.get_mut(pose).ok_or_else(gone)?.name = named(name)?,
        PoseEdit::Delete { pose } if pose < poses.len() => drop(poses.remove(pose)),
        PoseEdit::Delete { .. } => return Err(gone()),
        PoseEdit::Copy { pose } => {
            let StoredPose { name, from: _, frame, offsets } = poses.get(pose).ok_or_else(gone)?;
            let key = |offset: &StoredOffset| Copied {
                bone: offset.bone.clone(),
                key: OffsetKey { frame: 0, offset: offset.offset(), ease: None },
            };
            let offsets: Vec<_> = offsets.iter().map(key).collect();
            tracing::info!("{}", words.format("ANIM_Poses_Copied", &[name, &offsets.len()]));
            let copied = CopiedOffsets { from: name.clone(), frame: *frame, offsets };
            project.parts.get_or_default::<Clipboard>().offsets = Some(copied);
            emit(project, ViewChange::Selection);
            return Ok(());
        }
    }
    write(project, poses)?;
    if let Some(text) = said {
        tracing::info!("{text}");
    }
    emit(project, ViewChange::Filter);
    Ok(())
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "ApplyAnimationPose")]
struct ApplyPose {
    clip: u32,
    pose: usize,
    frame: i32,
    /// How much of it: 0 for what the bones do now, 1 for the pose.
    blend: f32,
    /// Only for the selected bones.
    selected: bool,
}

/// Puts a pose on a clip, as keys of the active layer.
fn apply(project: &mut Project, args: ApplyPose) -> Result<()> {
    let clip = current(project, args.clip)?;
    let pose = read(project)?;
    let pose = pose.get(args.pose).ok_or_else(|| AppError::not_found("The pose isn't there any more"))?;
    let open = opened(project)?;
    let tracks = Tracks::new(open, &clip);
    let (words, frame) = (tracks.words, args.frame);
    if !(0..=last_frame(&clip)).contains(&frame) || !(0.0..=1.0).contains(&args.blend) {
        return Err(AppError::invalid("The clip has no such frame, or the blend isn't between 0 and 1"));
    }
    let (bones, selected) = (bones_by_name(tracks.skeleton), tracks.selected(project));
    let only = args.selected.then(|| -> BTreeSet<_> {
        let name = |track: &KeyTrack| match track {
            KeyTrack::Root => ROOT_NAME.to_owned(),
            KeyTrack::Bone(track) => tracks.bone_name(*track),
        };
        selected.iter().map(name).collect()
    });
    let (mut result, mut count, mut missing) = (sb_clip::editable::EditableClip::clone(&clip), 0, Vec::new());
    for stored in pose.offsets.iter().filter(|stored| only.as_ref().is_none_or(|only| only.contains(&stored.bone))) {
        let track = match stored.bone.as_str() {
            ROOT_NAME => Some(KeyTrack::Root),
            name => bones.get(name).and_then(|bone| tracks.of(*bone)),
        };
        let Some(track) = track else {
            missing.push(stored.bone.clone());
            continue;
        };
        let (now, to) = (clip.offset_at(track, frame as f32), stored.offset());
        let short = if now.rotation.dot(to.rotation) < 0.0 { -to.rotation } else { to.rotation };
        let offset = BoneOffset {
            rotation: now.rotation.slerp(short, args.blend).normalize(),
            translation: now.translation.lerp(to.translation, args.blend),
        };
        result = result.with_key(track, OffsetKey { frame, offset, ease: None });
        count += 1;
    }
    let clip_name = open.source(args.clip)?.name.as_str();
    let title = words.format("ANIM_Action_Pose_Apply", &[&pose.name, &frame, &clip_name]);
    let problem = match (count, missing.is_empty()) {
        (_, false) => Some(words.format("ANIM_Poses_Missing", &[&pose.name, &clip_name, &missing.join(", ")])),
        (0, true) => Some(words.format("ANIM_Poses_Nothing", &[&pose.name])),
        _ => None,
    };
    if count > 0 {
        edit_clip(project, args.clip, result, title)?;
    }
    if let Some(problem) = problem {
        tracing::warn!("{problem}");
    }
    Ok(())
}
