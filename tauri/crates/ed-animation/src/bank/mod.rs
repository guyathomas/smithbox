//! The open character with the work on its clips.
//!
//! [`AnimationBank`] is a part of the project, there as long as the editor is loaded. One character is open at a time, with one
//! document for all of its clips and one history. A clip that is edited is an [`EditableClip`] of its own, which each edit
//! replaces. There are three versions of it: the one that plays, the one in the [work files](crate::work), which save writes,
//! and the one in the anibnd, which export writes.
//!
//! Decoding a clip takes up to a second, so nothing here does it while the project is locked: [`clip`] is for tasks.

mod action;
mod assets;
mod character;
mod commands;
mod export;
mod opening;
mod saving;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use indexmap::IndexMap;
use sb_clip::editable::EditableClip;
use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::{AppError, DocId, Event, HistoryId, Part, Project, Registry, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;

use crate::checks::{GravityCheck, TimeActs};
use crate::names::{animation_id, animation_name, category_size};
use crate::work::ManifestClip;

pub use action::{
    add_clip, delete_clip, edit_clip, edit_clips, live_clip, put_clips, rename_clip, revert_clip, PutInto,
};
pub use assets::{scan_assets, AssetsWithClips};
pub(crate) use character::Source;
pub use character::{characters, kind_of, AnimationCharacter, ClipSource, GameFormat};
pub use commands::*;
pub use export::{export, Exported};
pub use opening::{inspect, navigate, open, open_while, AnimationEditor, Inspection, Open, Wanted};

/// The editor's id, also for the keys of its documents.
pub const EDITOR: &str = "animation";

/// Every edit is in this history.
pub const HISTORY: HistoryId = HistoryId { editor: EDITOR, view: 0 };

pub fn register(r: &mut Registry) {
    r.editor(Arc::new(AnimationEditor));
    commands::register(r);
}

/// What the editor has of a project.
#[derive(Debug, Default)]
pub struct AnimationBank {
    open: Option<OpenCharacter>,
    /// What a link or a click asked for, which the page opens.
    pub(crate) wanted: Option<Wanted>,
    assets: AssetsWithClips,
    /// Identifies the work files and animation binders the next read should see.
    source_revision: AtomicU32,
}

impl Part for AnimationBank {}

/// The open character.
#[derive(Debug)]
pub struct OpenCharacter {
    pub doc: DocId,
    pub character: Arc<AnimationCharacter>,
    /// By animation ID, without the deleted ones.
    clips: Vec<Arc<ClipSource>>,
    selected: Option<u32>,
    /// The clips with work, as they play.
    edited: IndexMap<u32, Version>,
    /// Those of the work files.
    stored: IndexMap<u32, Version>,
    /// Those that the anibnds have.
    exported: HashMap<u32, Arc<EditableClip>>,
    /// Clips of the anibnds that the next export takes out.
    deleted: Vec<Arc<ClipSource>>,
    /// Work files that couldn't be read. They are kept.
    unreadable: Vec<ManifestClip>,
    /// Set while the work files are written, and left so if that fails: then the next save writes all of them.
    is_half_saved: Arc<AtomicBool>,
    pub time_acts: Arc<TimeActs>,
    pub gravity: GravityCheck,
}

/// A clip with what it is at some time.
#[derive(Debug, Clone)]
struct Version {
    source: Arc<ClipSource>,
    clip: Arc<EditableClip>,
}

/// How far the work on a clip has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipState {
    pub is_edited: bool,
    /// The work files have something else.
    pub is_unsaved: bool,
    /// The anibnd has something else.
    pub is_unexported: bool,
}

fn is_same(a: Option<&Arc<EditableClip>>, b: Option<&Arc<EditableClip>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

impl AnimationBank {
    /// Call under the project lock after replacing animation binders or saved work.
    /// A reader that began before the write must discard its snapshot.
    pub fn sources_changed(project: &Project) {
        if let Ok(bank) = project.parts.get::<Self>() {
            bank.source_revision.store(project.new_id(), Relaxed);
        }
    }

    fn revision(&self) -> u32 {
        self.source_revision.load(Relaxed)
    }

    /// `NotFound` when no character is open.
    pub fn open(&self) -> Result<&OpenCharacter> {
        self.open.as_ref().ok_or_else(|| AppError::not_found("No character is open"))
    }

    pub(crate) fn open_mut(&mut self) -> Result<&mut OpenCharacter> {
        self.open.as_mut().ok_or_else(|| AppError::not_found("No character is open"))
    }

    pub fn assets(&self) -> &AssetsWithClips {
        &self.assets
    }
}

impl OpenCharacter {
    pub fn clips(&self) -> &[Arc<ClipSource>] {
        &self.clips
    }

    /// `NotFound` when it was deleted.
    pub fn source(&self, clip: u32) -> Result<&Arc<ClipSource>> {
        self.clips
            .iter()
            .find(|source| source.id == clip)
            .ok_or_else(|| AppError::not_found("The clip isn't there any more"))
    }

    pub fn find(&self, name: &str) -> Option<&Arc<ClipSource>> {
        self.clips.iter().find(|source| source.name.eq_ignore_ascii_case(name))
    }

    pub fn selected(&self) -> Option<&Arc<ClipSource>> {
        self.selected.and_then(|clip| self.source(clip).ok())
    }

    /// The version with work, saved or not. `None` for a clip as its file has it.
    pub fn edited(&self, clip: u32) -> Option<&Arc<EditableClip>> {
        self.edited.get(&clip).map(|version| &version.clip)
    }

    pub fn state(&self, clip: u32) -> ClipState {
        let edited = self.edited(clip);
        ClipState {
            is_edited: edited.is_some(),
            is_unsaved: !is_same(edited, self.stored.get(&clip).map(|version| &version.clip)),
            is_unexported: edited.is_some() && !is_same(edited, self.exported.get(&clip)),
        }
    }

    pub fn deleted(&self) -> &[Arc<ClipSource>] {
        &self.deleted
    }

    /// The files that an export writes, in the order of their first clip with work.
    pub fn unexported_binders(&self) -> Vec<VfsPath> {
        let edited = self.edited.values().filter(|version| self.state(version.source.id).is_unexported);
        let mut binders = Vec::new();
        for source in edited.map(|version| &version.source).chain(&self.deleted) {
            if !binders.contains(&source.binder) {
                binders.push(source.binder.clone());
            }
        }
        binders
    }

    /// Whether the time acts or the behaviors play an animation.
    pub fn is_used(&self, animation: i64) -> bool {
        let behaviors = self.character.behavior_clips.as_ref();
        self.time_acts.uses(animation) || behaviors.is_some_and(|clips| clips.contains(&animation))
    }

    /// The first name after a clip's that is free in its category.
    pub fn free_name(&self, source: &ClipSource) -> Option<String> {
        let game = self.character.format.game;
        let size = category_size(game);
        let taken: std::collections::HashSet<_> = self.clips.iter().map(|clip| clip.animation_id).collect();
        let end = (source.animation_id / size + 1) * size;
        let id = (source.animation_id + 1..end).find(|id| !taken.contains(id))?;
        Some(animation_name(game, id))
    }

    /// The animation ID for a new clip with a name, which can be in either form. `Invalid` says why it can't have it.
    pub fn new_id(&self, name: &str) -> Result<i64> {
        let GameFormat { game, words, .. } = &self.character.format;
        let Some(id) = animation_id(*game, name.trim()) else {
            let form = if category_size(*game) == 10_000 { "aXX_YYYY" } else { "aXXX_YYYYYY" };
            let example = animation_name(*game, 3500);
            return Err(AppError::invalid(words.format("ANIM_New_Id_Bad_Name", &[&form, &example.as_str()])));
        };
        let name = animation_name(*game, id);
        if self.clips.iter().any(|clip| clip.animation_id == id || clip.name.eq_ignore_ascii_case(&name)) {
            return Err(AppError::invalid(words.format("ANIM_New_Id_Taken", &[&name.as_str()])));
        }
        Ok(id)
    }
}

/// The open character's part, for reading.
pub fn opened(project: &Project) -> Result<&OpenCharacter> {
    project.parts.get::<AnimationBank>()?.open()
}

/// Shows another clip in the page.
pub fn select_clip(project: &mut Project, clip: Option<u32>) -> Result<()> {
    let open = project.parts.get_mut::<AnimationBank>()?.open_mut()?;
    if let Some(clip) = clip {
        open.source(clip)?;
    }
    if std::mem::replace(&mut open.selected, clip) != clip {
        emit(project, ViewChange::Selection);
        crate::page::show_selected(project);
    }
    Ok(())
}

/// A clip as it plays now, with its keys. Decodes it if that is needed, so call it in a task. `None` when it can't be decoded.
pub fn clip(cx: &TaskContext, clip: u32) -> Result<Option<Arc<EditableClip>>> {
    let (character, source, edited) = cx.read(|project| {
        let open = opened(project)?;
        Ok((open.character.clone(), open.source(clip)?.clone(), open.edited(clip).cloned()))
    })?;
    Ok(edited.or_else(|| character.saved_clip(&source)))
}

/// The clip as it plays now, if that is known without decoding.
pub(crate) fn decoded_clip(open: &OpenCharacter, clip: u32) -> Result<Option<Arc<EditableClip>>> {
    let source = open.source(clip)?;
    Ok(open.edited(clip).cloned().or_else(|| source.saved.get().cloned().flatten()))
}

/// The clip for an edit, which usually was decoded to be shown.
pub(crate) fn editable_clip(project: &Project, clip: u32) -> Result<Arc<EditableClip>> {
    let open = opened(project)?;
    let source = open.source(clip)?;
    let clip = open.edited(clip).cloned().or_else(|| open.character.saved_clip(source));
    clip.ok_or_else(|| unreadable(open, source))
}

fn unreadable(open: &OpenCharacter, source: &ClipSource) -> AppError {
    let words = &open.character.format.words;
    AppError::unsupported(words.format("ANIM_Clip_Unreadable", &[&source.name.as_str()]))
}

/// The clip, or an error with a message for the user.
pub(crate) fn readable_clip(cx: &TaskContext, id: u32) -> Result<Arc<EditableClip>> {
    if let Some(clip) = clip(cx, id)? {
        return Ok(clip);
    }
    cx.read(|project| {
        let open = opened(project)?;
        Err(unreadable(open, open.source(id)?))
    })
}

/// What a clip is compared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareWith {
    /// The clip as the project's anibnd had it when the character was opened.
    Anibnd,
    Vanilla,
}

/// Another version of a clip, to play beside it. For a new clip it is that of the clip it was made from. `None` when there is
/// none. For a task, as [`clip`].
pub fn compared_clip(cx: &TaskContext, clip: u32, with: CompareWith) -> Result<Option<Arc<EditableClip>>> {
    let (character, source, files) = cx.read(|project| {
        let open = opened(project)?;
        let files = project.parts.get::<ProjectModel>()?.files.clone();
        Ok((open.character.clone(), open.source(clip)?.clone(), files))
    })?;
    Ok(match with {
        CompareWith::Anibnd => character.saved_clip(source.in_file()),
        CompareWith::Vanilla => character.vanilla_clip(&source, &files),
    })
}

pub(crate) fn emit(project: &Project, change: ViewChange) {
    let editor = EDITOR.to_owned();
    project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor, view: HISTORY.view, change }));
}

/// Tells the page that something beside the clips was read again.
pub(crate) fn emit_refreshed(project: &Project) {
    emit(project, ViewChange::Active);
}
