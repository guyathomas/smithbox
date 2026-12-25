use std::collections::HashSet;
use std::sync::Arc;

use sb_clip::editable::{ClipImportSource, EditableClip, ImportMissingBones, ImportRootMotion, RetargetSettings};
use sb_contract::{AppError, Part, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_fbx::{
    normalise_name, root_motion_candidates, FbxDocument, FbxImportSettings, FbxImportedTake, FbxScene, ROOT_MOTION_NODE,
};
use sb_project::project_model::ProjectModel;
use sb_resources::animation_data::SkeletonData;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::interchange::{imported, own_skeleton, retargeted, rounded, ImportReport};
use super::{file_name, Handedness, Report};
use crate::bank::{opened, put_clips, readable_clip, select_clip, AnimationCharacter, OfClip, PutInto};
use crate::names::animation_name;
use crate::retarget::{file_skeleton_key, map_info, mapped, MapInfo, Preset, PresetOf};

pub(super) fn register(r: &mut Registry) {
    r.task("animation/fbx/clip", of_clip);
    r.task("animation/fbx/open", |cx, args: OpenArgs| open(&cx, &args));
    r.task("animation/fbx/take", |cx, args: OfTake| take(&cx, &args));
    r.task("animation/fbx/map", |cx, args: OfMap| map(&cx, &args));
    r.task("animation/fbx/import", |cx, args: ImportArgs| import(&cx, &args));
    r.task("animation/fbx/reimport", |cx, args: OfClip| reimport(&cx, args.clip));
}

struct File {
    path: String,
    scene: FbxScene,
}

impl File {
    fn read(cx: &TaskContext, path: &str) -> Result<Self> {
        let read = || -> Result<_> {
            let data = std::fs::read(path).map_err(|error| AppError::invalid(error.to_string()))?;
            Ok(FbxScene::read(&FbxDocument::from_bytes(&data)?)?)
        };
        let scene = read().map_err(|error| {
            let words = cx.shared().get::<sb_settings::Localization>();
            let message = words.format("ANIM_Fbx_Import_Read_Failed", &[&file_name(path), &error.message]);
            AppError { message, ..error }
        })?;
        Ok(Self { path: path.to_owned(), scene })
    }
}

/// What a take was sampled with.
#[derive(Debug, Clone, PartialEq)]
struct Sampling {
    take: String,
    handedness: sb_fbx::interchange::InterchangeHandedness,
    root_node: Option<String>,
    frame_rate: f64,
}

/// A take and its own skeleton with it.
struct Sampled {
    take: FbxImportedTake,
    own: Option<(SkeletonData, EditableClip)>,
}

/// The file that takes are imported from, and the take that was asked for last, as sampling is slow.
#[derive(Default)]
struct OpenFile {
    file: Option<Arc<File>>,
    sampled: Option<(Sampling, Arc<Sampled>)>,
}

impl Part for OpenFile {}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "FbxOfClip")]
#[serde(rename_all = "camelCase")]
struct ClipInfo {
    clip: u32,
    root_motion: bool,
    /// The bones that root motion can be taken from.
    root_bones: Vec<String>,
    /// The file that it was imported from.
    imported_from: Option<ImportedFrom>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "FbxImportedFrom")]
struct ImportedFrom {
    file: String,
    path: String,
    take: String,
}

fn of_clip(cx: TaskContext, args: OfClip) -> Result<ClipInfo> {
    let clip = readable_clip(&cx, args.clip)?;
    let character = cx.read(|project| Ok(opened(project)?.character.clone()))?;
    let skeleton = character.skeleton();
    let bones = clip.root_motion_sources(skeleton).into_iter().map(|bone| skeleton.bones[bone].name.clone());
    Ok(ClipInfo {
        clip: args.clip,
        root_motion: clip.effective_root_motion().is_some(),
        root_bones: bones.collect(),
        imported_from: clip.imported_from.as_ref().map(|from| ImportedFrom {
            file: file_name(&from.path),
            path: from.path.clone(),
            take: from.take.clone(),
        }),
    })
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OpenFbx")]
struct OpenArgs {
    path: String,
    /// The clip that something is to be imported into, for the suggestions.
    clip: u32,
    handedness: Handedness,
}

/// An open file, and how it would be imported.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "FbxFile")]
#[serde(rename_all = "camelCase")]
struct FileInfo {
    path: String,
    name: String,
    models: usize,
    frame_rate: String,
    /// Which axes are up and to the front.
    axes: String,
    takes: Vec<String>,
    /// The nodes that can be read as root motion. The first is the most likely one.
    root_nodes: Vec<String>,
    /// The take with the name of the clip, or the first.
    take: String,
    root_motion: RootMotion,
    /// Fewer than half of the clip's bones are in the file.
    retarget: bool,
}

/// Where the root motion comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "FbxRootMotion")]
enum RootMotion {
    FromNode,
    FromBone,
    /// The clip keeps its own.
    Keep,
    None,
}

/// What the bones do that aren't in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "FbxMissingBones")]
enum MissingBones {
    KeepClip,
    RestPose,
}

/// How a take is imported.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "FbxImportSettings")]
#[serde(rename_all = "camelCase")]
struct How {
    take: String,
    handedness: Handedness,
    root_motion: RootMotion,
    /// For root motion from a node.
    root_node: Option<String>,
    /// For root motion from a bone.
    root_bone: Option<String>,
    missing_bones: MissingBones,
    /// The file has another skeleton, whose bones are matched to those of the character.
    retarget: bool,
}

impl How {
    fn source(&self, path: &str) -> ClipImportSource {
        ClipImportSource {
            path: path.to_owned(),
            take: self.take.clone(),
            handedness: self.handedness.into(),
            root_motion: match self.root_motion {
                RootMotion::FromNode => ImportRootMotion::FromNode,
                RootMotion::FromBone => ImportRootMotion::FromBone,
                RootMotion::Keep => ImportRootMotion::Keep,
                RootMotion::None => ImportRootMotion::None,
            },
            missing_bones: match self.missing_bones {
                MissingBones::KeepClip => ImportMissingBones::KeepClip,
                MissingBones::RestPose => ImportMissingBones::RestPose,
            },
            retarget: self.retarget,
            root_node: self.root_node.clone().filter(|_| self.root_motion == RootMotion::FromNode),
            root_bone: self.root_bone.clone().filter(|_| self.root_motion == RootMotion::FromBone),
        }
    }
}

fn sampling(how: &ClipImportSource, template: &EditableClip) -> Sampling {
    let root_node = match how.root_motion {
        ImportRootMotion::FromNode => how.root_node.clone().filter(|node| !node.is_empty()),
        // The node stays above the bone then
        ImportRootMotion::FromBone => Some(String::new()),
        _ => None,
    };
    let duration = template.frame_duration;
    Sampling {
        take: how.take.clone(),
        handedness: how.handedness,
        root_node: Some(root_node.unwrap_or_else(|| ROOT_MOTION_NODE.to_owned())),
        frame_rate: if duration > 0.0 { 1.0 / f64::from(duration) } else { 30.0 },
    }
}

fn sample(cx: &TaskContext, file: &Arc<File>, sampling: Sampling) -> Result<Arc<Sampled>> {
    let known = cx.read(|project| {
        let Ok(open) = project.parts.get::<OpenFile>() else { return Ok(None) };
        let is_open = open.file.as_ref().is_some_and(|open| Arc::ptr_eq(open, file));
        Ok(open.sampled.as_ref().filter(|(of, _)| is_open && *of == sampling).map(|(_, sampled)| sampled.clone()))
    })?;
    if let Some(known) = known {
        return Ok(known);
    }
    let settings = FbxImportSettings {
        handedness: sampling.handedness,
        take: Some(sampling.take.clone()),
        frame_rate: sampling.frame_rate,
        root_motion_node: sampling.root_node.clone(),
    };
    let read = || -> sb_io::Result<Sampled> {
        let take = FbxImportedTake::sample(&file.scene, &settings)?;
        let own = own_skeleton(&take)?;
        Ok(Sampled { take, own })
    };
    let sampled = Arc::new(read().map_err(|error| {
        let words = cx.shared().get::<sb_settings::Localization>();
        AppError::invalid(words.format("ANIM_Fbx_Import_Failed", &[&file_name(&file.path), &error.to_string()]))
    })?);
    cx.edit(|project| {
        if let Ok(open) = project.parts.get_mut::<OpenFile>() {
            if open.file.as_ref().is_some_and(|open| Arc::ptr_eq(open, file)) {
                open.sampled = Some((sampling, sampled.clone()));
            }
        }
        Ok(())
    })?;
    Ok(sampled)
}

fn open_file(cx: &TaskContext) -> Result<Arc<File>> {
    let file = cx.read(|project| Ok(project.parts.get::<OpenFile>().ok().and_then(|open| open.file.clone())))?;
    file.ok_or_else(|| AppError::not_found("No FBX file is open"))
}

/// How many bones of the clip are in the file by their names, and how many there are.
fn matches(take: &FbxImportedTake, clip: &EditableClip, skeleton: &SkeletonData) -> (usize, usize) {
    let bones = (0..clip.track_count()).filter_map(|track| clip.bone_of(track)).filter_map(|b| skeleton.bones.get(b));
    let found = bones.clone().filter(|bone| take.world_of(&bone.name).is_some()).count();
    (found, bones.count())
}

fn open(cx: &TaskContext, args: &OpenArgs) -> Result<FileInfo> {
    let clip = readable_clip(cx, args.clip)?;
    let (character, name) = cx.read(|project| {
        let open = opened(project)?;
        Ok((open.character.clone(), open.source(args.clip)?.name.clone()))
    })?;
    let file = Arc::new(File::read(cx, &args.path)?);
    cx.edit(|project| {
        project.parts.insert(OpenFile { file: Some(file.clone()), sampled: None });
        Ok(())
    })?;

    let scene = &file.scene;
    let takes: Vec<_> = scene.stacks.iter().map(|stack| stack.name.clone()).collect();
    let is_named = |take: &&String| normalise_name(take).eq_ignore_ascii_case(&name);
    let take = takes.iter().find(is_named).or(takes.first()).cloned().unwrap_or_default();
    let root_nodes = root_motion_candidates(scene);
    let is_own = root_nodes.iter().any(|node| node == ROOT_MOTION_NODE);
    let mut how = How {
        take: take.clone(),
        handedness: args.handedness,
        root_motion: if is_own { RootMotion::FromNode } else { RootMotion::Keep },
        root_node: root_nodes.first().cloned(),
        root_bone: None,
        missing_bones: MissingBones::KeepClip,
        retarget: false,
    };
    let sampled = sample(cx, &file, sampling(&how.source(&file.path), &clip))?;
    let (found, all) = matches(&sampled.take, &clip, character.skeleton());
    how.retarget = found * 2 < all;
    Ok(FileInfo {
        path: file.path.clone(),
        name: file_name(&file.path),
        models: scene.models.len(),
        frame_rate: rounded(scene.frame_rate, 2),
        axes: scene.axis_summary(),
        takes,
        root_nodes,
        take,
        root_motion: how.root_motion,
        retarget: how.retarget,
    })
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfFbxTake")]
struct OfTake {
    /// The clip that it is to be imported into.
    clip: u32,
    how: How,
}

/// What a take has for a clip.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "FbxTake")]
#[serde(rename_all = "camelCase")]
struct TakeInfo {
    /// How many bones of the clip are in the file.
    matched: usize,
    tracks: usize,
    /// The file's own skeleton, for its preset.
    joints: Vec<String>,
    /// Its rest pose is the bind pose of the file.
    has_bind_pose: bool,
}

fn sampled_for(cx: &TaskContext, clip: u32, how: &How) -> Result<(Arc<EditableClip>, Arc<Sampled>)> {
    let file = open_file(cx)?;
    let clip = readable_clip(cx, clip)?;
    let sampled = sample(cx, &file, sampling(&how.source(&file.path), &clip))?;
    Ok((clip, sampled))
}

fn joints(take: &FbxImportedTake) -> Vec<String> {
    take.joints.iter().map(|joint| joint.name.clone()).collect()
}

fn take(cx: &TaskContext, args: &OfTake) -> Result<TakeInfo> {
    let (clip, sampled) = sampled_for(cx, args.clip, &args.how)?;
    let character = cx.read(|project| Ok(opened(project)?.character.clone()))?;
    let (matched, tracks) = matches(&sampled.take, &clip, character.skeleton());
    let has_bind_pose = sampled.take.rest_from_bind_pose;
    Ok(TakeInfo { matched, tracks, joints: joints(&sampled.take), has_bind_pose })
}

/// What becomes of the bones when a take is retargeted with a preset.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfFbxMap")]
struct OfMap {
    clip: u32,
    how: How,
    preset: Preset,
}

fn map(cx: &TaskContext, args: &OfMap) -> Result<Option<MapInfo>> {
    let (_, sampled) = sampled_for(cx, args.clip, &args.how)?;
    let character = cx.read(|project| Ok(opened(project)?.character.clone()))?;
    let Some((own, _)) = &sampled.own else { return Ok(None) };
    let (map, scale) = mapped(own, character.skeleton(), &args.preset);
    Ok(Some(map_info(&map, scale, character.skeleton(), None)))
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ImportFbx")]
struct ImportArgs {
    clip: u32,
    how: How,
    /// For another skeleton.
    preset: Option<Preset>,
    into: Into,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "FbxImportInto")]
#[serde(tag = "kind")]
enum Into {
    /// The clip gets the frames of the take.
    Clip,
    /// A new clip like it.
    New { name: String },
    /// A new clip for each take, by the names of the takes.
    AllTakes,
}

/// Makes a clip of a take. `target` is the name of the one it is for. Gives what there is to say about it, too.
fn build(
    cx: &TaskContext,
    character: &AnimationCharacter,
    template: &EditableClip,
    file: &Arc<File>,
    how: ClipImportSource,
    preset: Option<&Preset>,
    target: &str,
) -> Result<(EditableClip, String)> {
    let words = &character.format.words;
    let name = file_name(&how.path);
    let invalid = |message: String| Err(AppError::invalid(message));
    let failed =
        |error: sb_io::Error| AppError::invalid(words.format("ANIM_Fbx_Import_Failed", &[&name, &error.to_string()]));
    let sampled = sample(cx, file, sampling(&how, template))?;
    let (take, skeleton) = (&sampled.take, character.skeleton());
    let mut report = ImportReport::default();
    let mut from_other = None;
    let made = if how.retarget {
        let Some((own, clip)) = &sampled.own else {
            return invalid(words.get("ANIM_Fbx_Import_No_Joints").to_owned());
        };
        let preset = match preset {
            Some(preset) => preset.clone(),
            // As it is now, when a clip is imported again
            None => {
                let files = cx.read(|project| Ok(project.parts.get::<ProjectModel>()?.files.clone()))?;
                let path = PresetOf::File { key: &file_skeleton_key(&joints(take)) }.path(&character.set)?;
                Preset::read(&files, words, &path)
            }
        };
        let (map, scale) = mapped(own, skeleton, &preset);
        let settings = RetargetSettings {
            scale: preset.scale.unwrap_or(scale),
            master_offset: preset.offset(),
            level_first_frame: preset.level_first_frame,
            ..RetargetSettings::default()
        };
        let scale = format!("{:.3}", settings.scale);
        let counts = [map.mapped_count(), skeleton.bones.len(), own.bones.len()];
        let [mapped, bones, joints] = &counts;
        from_other = Some(words.format("ANIM_Fbx_Imported_Retarget", &[mapped, bones, joints, &scale]));
        retargeted(template, skeleton, own, clip, &map, &settings, &how, &mut report)
    } else {
        imported(template, skeleton, take, &how, &mut report)
    }
    .map_err(failed)?;
    if report.matched == 0 {
        return invalid(match how.retarget {
            true => words.format("ANIM_Fbx_Import_No_Map", &[&name]),
            false => words.format("ANIM_Fbx_Import_No_Match", &[&name, &skeleton.bones.len()]),
        });
    }

    let mut text = vec![words
        .format("ANIM_Fbx_Imported", &[&take.take, &name, &target, &report.matched, &report.tracks, &report.frames])];
    text.extend(from_other);
    if report.still > 0 {
        text.push(words.format("ANIM_Fbx_Imported_Still", &[&report.still]));
    }
    if report.has_root_motion {
        let node = take.root_motion.as_ref().map_or("", |motion| &motion.node);
        text.push(words.format("ANIM_Fbx_Imported_Root_Motion_Node", &[&node]));
    }
    if let Some(bone) = &report.root_bone {
        text.push(words.format("ANIM_Fbx_Imported_Root_Motion_Bone", &[bone]));
    }
    if report.floats > 0 {
        text.push(words.format("ANIM_Fbx_Imported_Floats", &[&report.floats]));
    }
    if !report.unmatched.is_empty() {
        let count = report.unmatched.len();
        let more = if count > 8 { ", ..." } else { "" };
        let names = report.unmatched.iter().take(8).cloned().collect::<Vec<_>>().join(", ") + more;
        let rests = how.retarget || how.missing_bones == ImportMissingBones::RestPose;
        let fate =
            words.get(if rests { "ANIM_Fbx_Import_Missing_RestPose" } else { "ANIM_Fbx_Import_Missing_KeepClip" });
        text.push(words.format("ANIM_Fbx_Imported_Unmatched", &[&count, &names, &fate]));
    }
    if report.unused_joints > 0 {
        text.push(words.format("ANIM_Fbx_Imported_Unused", &[&report.unused_joints]));
    }
    let notes: Vec<_> = take.notes.iter().chain(&report.notes).cloned().collect();
    if !notes.is_empty() {
        text.push(format!("{}.", notes.join("; ")));
    }
    let text = text.join(" ");
    tracing::info!("{text} ({})", how.path);
    Ok((made.edited(|clip| clip.imported_from = Some(Arc::new(how))), text))
}

fn import(cx: &TaskContext, args: &ImportArgs) -> Result<Report> {
    let file = open_file(cx)?;
    let template = readable_clip(cx, args.clip)?;
    let (character, doc, name, new_name) = cx.read(|project| {
        let open = opened(project)?;
        let new_name = match &args.into {
            Into::New { name } => Some(animation_name(open.character.game(), open.new_id(name)?)),
            _ => None,
        };
        Ok((open.character.clone(), open.doc, open.source(args.clip)?.name.clone(), new_name))
    })?;
    let words = &character.format.words;
    let from = file_name(&file.path);
    let how = args.how.source(&file.path);
    let preset = args.preset.as_ref();
    let mut results = Vec::new();
    let (step, report) = match &args.into {
        Into::Clip => {
            let (made, text) = build(cx, &character, &template, &file, how, preset, &name)?;
            results.push((PutInto::Clip(args.clip), made));
            (words.format("ANIM_Action_Fbx_Import", &[&from, &name]), Report { text, warns: false })
        }
        Into::New { .. } => {
            let new_name = new_name.unwrap_or_default();
            let (made, text) = build(cx, &character, &template, &file, how, preset, &new_name)?;
            let step = words.format("ANIM_Action_Fbx_Import_New", &[&from, &new_name, &name]);
            results.push((PutInto::New { template: args.clip, name: new_name }, made));
            (step, Report { text, warns: false })
        }
        Into::AllTakes => {
            let takes = &file.scene.stacks;
            let (mut taken, mut passed) = (HashSet::new(), Vec::new());
            for (at, stack) in takes.iter().enumerate() {
                cx.progress(at, takes.len())?;
                let id = cx.read(|project| Ok(opened(project)?.new_id(normalise_name(&stack.name)).ok()))?;
                let Some(id) = id.filter(|id| taken.insert(*id)) else {
                    passed.push(stack.name.clone());
                    continue;
                };
                let own = animation_name(character.game(), id);
                let how = ClipImportSource { take: stack.name.clone(), ..how.clone() };
                match build(cx, &character, &template, &file, how, preset, &own) {
                    Ok((made, _)) => results.push((PutInto::New { template: args.clip, name: own }, made)),
                    Err(error) => {
                        cx.check()?;
                        tracing::error!(details = error.details.as_deref(), "{}", error.message);
                        passed.push(stack.name.clone());
                    }
                }
            }
            let count = results.len();
            let mut text = words.format("ANIM_Fbx_Import_All_Done", &[&count, &takes.len(), &from]);
            if !passed.is_empty() {
                let more = if passed.len() > 10 { ", ..." } else { "" };
                let names = passed.iter().take(10).cloned().collect::<Vec<_>>().join(", ") + more;
                text = format!("{text} {}", words.format("ANIM_Fbx_Import_All_Skipped", &[&names]));
            }
            tracing::info!("{text}");
            (words.format("ANIM_Action_Fbx_Import_All", &[&count, &from]), Report { text, warns: count == 0 })
        }
    };
    put(cx, doc, results, step, !matches!(args.into, Into::Clip))?;
    Ok(report)
}

fn reimport(cx: &TaskContext, clip: u32) -> Result<Report> {
    let template = readable_clip(cx, clip)?;
    let (character, doc, name) = cx.read(|project| {
        let open = opened(project)?;
        Ok((open.character.clone(), open.doc, open.source(clip)?.name.clone()))
    })?;
    let Some(from) = template.imported_from.as_deref().cloned() else {
        return Err(AppError::not_found(format!("{name} wasn't imported from a file")));
    };
    let file = Arc::new(File::read(cx, &from.path)?);
    let step = character.format.words.format("ANIM_Action_Fbx_Reimport", &[&file_name(&from.path), &name]);
    let (made, text) = build(cx, &character, &template, &file, from, None, &name)?;
    put(cx, doc, vec![(PutInto::Clip(clip), made)], step, false)?;
    Ok(Report { text, warns: false })
}

/// All in one step. `doc` is that of the character they were made for.
fn put(
    cx: &TaskContext,
    doc: sb_contract::DocId,
    clips: Vec<(PutInto, EditableClip)>,
    step: String,
    selects: bool,
) -> Result<()> {
    if clips.is_empty() {
        return Ok(());
    }
    cx.edit(|project| {
        project.take_back()?;
        let open = opened(project)?;
        if open.doc != doc {
            return Err(AppError::conflict(open.character.format.words.get("ANIM_Retarget_Character_Changed")));
        }
        let ids = put_clips(project, clips, step)?;
        if selects {
            select_clip(project, ids.first().copied())?;
        }
        Ok(())
    })
}
