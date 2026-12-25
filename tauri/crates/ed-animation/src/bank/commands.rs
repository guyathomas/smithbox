use sb_contract::{DocId, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_project::project_model::{AssetLayout, GameProfile, ProjectModel};
use sb_resources::animation_data::{is_supported_game, BlendMode, ModelKind};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{
    add_clip, characters, delete_clip, export, open, opened, readable_clip, rename_clip, revert_clip, scan_assets,
    select_clip, AnimationBank, Open,
};

pub fn register(r: &mut Registry) {
    r.query("animation/characters", |project, (): ()| Ok(characters(&project.parts.get::<ProjectModel>()?.locator)));
    r.query("animation/assets", assets);
    r.task("animation/assets/scan", |cx, (): ()| {
        cx.title(title(&cx, "ANIM_Assets_Scanning")?);
        scan_assets(&cx)
    });
    r.query("animation/state", state);
    r.query("animation/clips", clips);
    r.task("animation/open", |cx, args: OpenArgs| {
        let kind = args.kind.map(ModelKind::from);
        open(&cx, &Open { name: args.name, kind, discard: args.discard, clip: args.clip })
    });
    r.task("animation/export", |cx, (): ()| export_all(&cx));

    r.edit("animation/clip/select", |project, args: SelectClip| select_clip(project, args.clip));
    r.edit("animation/clip/delete", |project, args: OfClip| {
        edited(project, |project| delete_clip(project, args.clip).map(drop))
    });
    r.edit("animation/clip/revert", |project, args: OfClip| {
        edited(project, |project| revert_clip(project, args.clip).map(drop))
    });
    r.query("animation/clip/free-name", |project, args: OfClip| {
        let open = opened(project)?;
        Ok(open.free_name(open.source(args.clip)?))
    });
    r.query("animation/clip/name-problem", |project, args: ClipName| {
        Ok(opened(project)?.new_id(&args.name).err().map(|error| error.message))
    });
    r.task("animation/clip/duplicate", |cx, args: CopyClip| {
        let clip = readable_clip(&cx, args.clip)?;
        cx.edit(|project| {
            let open = opened(project)?;
            let old = open.source(args.clip)?.name.clone();
            let words = open.character.format.words.clone();
            let name = |new: &str| words.format("ANIM_Action_Duplicate", &[&new, &old.as_str()]);
            add_clip(project, args.clip, &args.name, clip, name)
        })
    });
    r.task("animation/clip/rename", |cx, args: CopyClip| {
        let clip = readable_clip(&cx, args.clip)?;
        cx.edit(|project| rename_clip(project, args.clip, &args.name, clip))
    });
    r.task("animation/clip/info", clip_info);
}

/// Edits without a live value in between, and gives the version of the document.
fn edited(project: &mut Project, edit: impl FnOnce(&mut Project) -> Result<()>) -> Result<u32> {
    let doc = opened(project)?.doc;
    edit(project)?;
    Ok(project.documents().version(doc).unwrap_or_default())
}

fn title(cx: &TaskContext, key: &str) -> Result<String> {
    // The numbers are in the progress of the task
    let words = cx.shared().get::<sb_settings::Localization>();
    let text = words.get(key).to_owned();
    Ok(text.split(['{', '.']).next().unwrap_or_default().trim().to_owned())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum AnimatedKind {
    Character,
    /// An object or asset, whose anibnd is in its own container.
    Asset,
}

impl From<ModelKind> for AnimatedKind {
    fn from(kind: ModelKind) -> Self {
        match kind {
            ModelKind::Character => Self::Character,
            ModelKind::Asset => Self::Asset,
        }
    }
}

impl From<AnimatedKind> for ModelKind {
    fn from(kind: AnimatedKind) -> Self {
        match kind {
            AnimatedKind::Character => Self::Character,
            AnimatedKind::Asset => Self::Asset,
        }
    }
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OpenAnimations")]
pub struct OpenArgs {
    pub name: String,
    /// Null to find out by the name.
    pub kind: Option<AnimatedKind>,
    /// Drops unsaved work of the open character. Without it that is an error of the code `Conflict`.
    pub discard: bool,
    /// The clip to select, by its name or animation ID.
    pub clip: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SelectAnimationClip")]
pub struct SelectClip {
    pub clip: Option<u32>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfAnimationClip")]
pub struct OfClip {
    pub clip: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "AnimationClipName")]
pub struct ClipName {
    /// `a000_003000`, or `a00_3000`.
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "CopyAnimationClip")]
pub struct CopyClip {
    pub clip: u32,
    pub name: String,
}

/// The objects and assets with clips, as far as `animation/assets/scan` found them.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimatedAssets")]
pub struct AssetList {
    pub names: Vec<String>,
    pub done: bool,
}

/// The open character. It changes with its document and with the `view-changed` events of the editor.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AnimationState {
    /// Whether the clips of the game can be read at all.
    pub supported: bool,
    /// Whether the game has assets. The older ones have objects.
    pub uses_assets: bool,
    pub open: Option<OpenAnimations>,
    /// What a link or a click asked for. Open it with `animation/open`, and ask first when there is unsaved work.
    pub wanted: Option<WantedAnimations>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "OpenAnimationsState")]
#[serde(rename_all = "camelCase")]
pub struct OpenAnimations {
    pub doc: DocId,
    pub name: String,
    pub kind: AnimatedKind,
    /// The character whose animations it plays, often itself.
    pub set: String,
    pub bones: usize,
    pub binders: Vec<String>,
    /// Those that an export writes.
    pub unexported_binders: Vec<String>,
    /// The clips that the next export takes out.
    pub deleted: Vec<String>,
    pub unsaved: bool,
    pub selected: Option<u32>,
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct WantedAnimations {
    pub name: String,
    pub clip: Option<String>,
}

/// The clips of the open character by animation ID.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationClips")]
pub struct ClipList {
    pub clips: Vec<ClipEntry>,
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationClipEntry")]
#[serde(rename_all = "camelCase")]
pub struct ClipEntry {
    pub id: u32,
    pub name: String,
    #[ts(type = "number")]
    pub animation: i64,
    pub binder: String,
    /// It isn't in the anibnd yet.
    pub is_new: bool,
    pub edited: bool,
    pub unsaved: bool,
    pub unexported: bool,
    pub has_time_act: bool,
    /// Its time acts or behaviors play it.
    pub used: bool,
}

/// What a clip is as it plays.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationClipInfo")]
#[serde(rename_all = "camelCase")]
pub struct ClipInfo {
    pub frames: usize,
    /// In seconds.
    pub duration: f32,
    pub frame_duration: f32,
    pub tracks: usize,
    pub additive: bool,
    pub root_motion: bool,
    /// The keys of all layers.
    pub keys: usize,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationExport")]
pub struct ExportResult {
    pub binders: Vec<String>,
    pub failures: Vec<String>,
    pub warnings: Vec<String>,
}

fn assets(project: &Project, (): ()) -> Result<AssetList> {
    let assets = project.parts.get::<AnimationBank>()?.assets();
    Ok(AssetList { names: assets.names.iter().cloned().collect(), done: assets.is_done })
}

fn state(project: &Project, (): ()) -> Result<AnimationState> {
    let bank = project.parts.get::<AnimationBank>()?;
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let paths = |paths: &[sb_project::vfs::VfsPath]| paths.iter().map(|path| path.as_str().to_owned()).collect();
    let open = bank.open().ok().map(|open| OpenAnimations {
        doc: open.doc,
        name: open.character.name.clone(),
        kind: open.character.kind.into(),
        set: open.character.set.clone(),
        bones: open.character.skeleton().bones.len(),
        binders: paths(&open.character.binders),
        unexported_binders: paths(&open.unexported_binders()),
        deleted: open.deleted().iter().map(|clip| clip.name.clone()).collect(),
        unsaved: project.documents().is_unsaved(open.doc),
        selected: open.selected().map(|clip| clip.id),
        version: project.version(),
    });
    let wanted = bank.wanted.clone().map(|wanted| WantedAnimations { name: wanted.name, clip: wanted.clip });
    let uses_assets = GameProfile::of(game).asset_layout != AssetLayout::Objects;
    Ok(AnimationState { supported: is_supported_game(game), uses_assets, open, wanted })
}

fn clips(project: &Project, (): ()) -> Result<ClipList> {
    let open = opened(project)?;
    let entry = |source: &std::sync::Arc<super::ClipSource>| {
        let state = open.state(source.id);
        ClipEntry {
            id: source.id,
            name: source.name.clone(),
            animation: source.animation_id,
            binder: source.binder.as_str().to_owned(),
            is_new: source.is_new(),
            edited: state.is_edited,
            unsaved: state.is_unsaved,
            unexported: state.is_unexported,
            has_time_act: open.time_acts.events(source.animation_id).is_some(),
            used: open.is_used(source.animation_id),
        }
    };
    Ok(ClipList { clips: open.clips().iter().map(entry).collect(), version: project.version() })
}

fn clip_info(cx: TaskContext, args: OfClip) -> Result<ClipInfo> {
    let clip = readable_clip(&cx, args.clip)?;
    Ok(ClipInfo {
        frames: clip.frame_count(),
        duration: clip.duration(),
        frame_duration: clip.frame_duration,
        tracks: clip.track_count(),
        additive: clip.blend_mode != BlendMode::Normal,
        root_motion: clip.effective_root_motion().is_some(),
        keys: clip.key_count(),
    })
}

fn export_all(cx: &TaskContext) -> Result<ExportResult> {
    let done = export(cx)?;
    let binders = done.binders.iter().map(|path| path.as_str().to_owned()).collect();
    Ok(ExportResult { binders, failures: done.failures, warnings: done.warnings })
}
