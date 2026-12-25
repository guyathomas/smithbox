//! Change Length (`CutsceneLengthDialog.cs`): what it will do, and doing it.

use sb_contract::{AppError, DocId, Project, Registry, Result, TaskContext};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::words;
use crate::core::bank::{animation_reader, commit, snapshot, CutsceneBank};
use crate::core::length::{change_length, set_length, LengthMode};
use crate::core::resource_types::ANIMATION;
use crate::core::{paths, Content};

/// More events than these are only counted.
const LISTED: usize = 12;
/// More frames than this no cut has.
const MOST_FRAMES: i32 = 1_000_000;

pub(super) fn register(r: &mut Registry) {
    r.query("cutscene/length/preview", preview);
    r.task("cutscene/length/change", |cx: TaskContext, args: ChangeLength| change(&cx, args));
}

/// What the clips do with the new length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "CutLengthMode")]
pub enum Mode {
    /// They keep their last pose in a longer cut.
    Hold,
    /// They start again in a longer cut.
    Loop,
    /// They change their speed, and events and keys move with them.
    Stretch,
}

impl From<Mode> for LengthMode {
    fn from(mode: Mode) -> Self {
        match mode {
            Mode::Hold => Self::Hold,
            Mode::Loop => Self::Loop,
            Mode::Stretch => Self::Stretch,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "ChangeCutLength")]
pub struct ChangeLength {
    pub view: u32,
    pub cutscene: DocId,
    pub cut: u32,
    /// The new number of frames, from 2 on.
    pub frames: i32,
    pub mode: Mode,
}

/// What a change does.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CutLengthPreview {
    pub extended: usize,
    pub trimmed: usize,
    pub removed: usize,
    /// The first of those that are removed.
    pub listed: Vec<String>,
    pub keys_dropped: usize,
    pub camera_keys_dropped: usize,
    /// How many folders of Havok files are written anew.
    pub folders: usize,
}

fn last_frame(frames: i32) -> i32 {
    frames.clamp(2, MOST_FRAMES) - 1
}

fn preview(project: &Project, args: ChangeLength) -> Result<CutLengthPreview> {
    let content = project.parts.get::<CutsceneBank>()?.content(args.cutscene)?;
    let mut copy = Content::clone(content);
    let preview = set_length(&mut copy, args.cut, last_frame(args.frames), args.mode.into())?;
    let cut = content.cut(args.cut).ok_or_else(super::no_cut)?;
    let removed = preview.removed.iter().filter_map(|event| cut.event(*event)).take(LISTED).map(|event| {
        let name = content.resource_of(event).map_or("?", |resource| &resource.data.name);
        let event = &event.data;
        let end = event.start_frame.saturating_add(event.duration);
        words(project, "CUTSCENE_Length_Preview_Event", &[&name, &event.id, &event.start_frame, &end])
    });
    let mut folders = Vec::new();
    for resource in cut.events().filter_map(|event| content.resource_of(event)) {
        let folder = resource.data.path.as_deref().filter(|_| resource.kind() == ANIMATION).and_then(paths::cut_folder);
        folders.extend(folder.filter(|folder| !folders.contains(folder)));
    }
    Ok(CutLengthPreview {
        extended: preview.extended,
        trimmed: preview.trimmed.len(),
        removed: preview.removed.len(),
        listed: removed.collect(),
        keys_dropped: preview.keys_dropped,
        camera_keys_dropped: preview.camera_keys_dropped,
        folders: folders.len(),
    })
}

/// Encodes the clips again outside of the lock, because that takes a while.
fn change(cx: &TaskContext, args: ChangeLength) -> Result<()> {
    let (before, reader, name) = cx.edit(|project| {
        let name = project.parts.get::<CutsceneBank>()?.cutscene(args.cutscene)?.name.clone();
        Ok((snapshot(project, args.cutscene)?, animation_reader(project)?, name))
    })?;
    let cut = before.cut(args.cut).ok_or_else(super::no_cut)?.clone();
    let mut after = Content::clone(&before);
    let changed = change_length(&mut after, args.cut, last_frame(args.frames), args.mode.into(), &reader, Some(cx));
    cx.check()?;
    cx.edit(|project| {
        let failed = |error: AppError| AppError {
            message: words(project, "CUTSCENE_Length_Failed", &[&error.message]),
            ..error
        };
        let (preview, report) = changed.map_err(failed)?;
        // Its Havok files are as a whole in the step, so that of another edit would be lost
        let now = project.parts.get::<CutsceneBank>()?.content(args.cutscene)?;
        if now.havok != before.havok || now.cut(args.cut).is_none_or(|now| now.duration != cut.duration) {
            return Err(AppError::conflict(words(project, "CUTSCENE_Length_Changed_Meanwhile", &[])));
        }
        commit(project, args.view, args.cutscene, "CUTSCENE_Length_Change", before, after)?;
        let mode = words(project, &format!("CUTSCENE_Length_Mode_{:?}", args.mode), &[]);
        let (old, new) = (preview.old_last + 1, preview.new_last + 1);
        let (extended, trimmed, removed) = (preview.extended, preview.trimmed.len(), preview.removed.len());
        let numbers: [&dyn sb_settings::localization::Argument; 9] =
            [&name, &cut.name, &old, &new, &mode, &extended, &trimmed, &removed, &report.written.len()];
        tracing::info!("{}", words(project, "CUTSCENE_Length_Applied", &numbers));
        for problem in &report.problems {
            tracing::error!("{problem}");
        }
        Ok(())
    })
}
