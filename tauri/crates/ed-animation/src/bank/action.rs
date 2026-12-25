//! The edits of clips (`AnimationEditActions.cs`).

use std::collections::BTreeSet;
use std::mem::swap;
use std::sync::Arc;

use sb_clip::editable::EditableClip;
use sb_contract::event::ViewChange;
use sb_contract::{Action, ChangedIds, Changes, Description, Project, Result};
use sb_edit::Edit;

use super::{emit, opened, AnimationBank, ClipSource, OpenCharacter, Version, HISTORY};

/// One step. Each of its changes takes the place of what it replaces, so that the action always holds the way back.
struct EditClips {
    changes: Vec<ClipChange>,
    name: String,
}

struct ClipChange {
    source: Arc<ClipSource>,
    is_listed: bool,
    /// Taken out of the anibnd by the next export.
    is_deleted: bool,
    /// `None` for the clip as its file has it.
    edited: Option<Arc<EditableClip>>,
}

impl ClipChange {
    fn flip(&mut self, open: &mut OpenCharacter) {
        let id = self.source.id;
        let listed = open.clips.iter().position(|clip| clip.id == id);
        match listed {
            Some(at) if !self.is_listed => {
                open.clips.remove(at);
            }
            None if self.is_listed => {
                let at = open.clips.partition_point(|clip| clip.animation_id <= self.source.animation_id);
                open.clips.insert(at, self.source.clone());
            }
            _ => {}
        }
        self.is_listed = listed.is_some();

        let deleted = open.deleted.iter().position(|clip| clip.id == id);
        match deleted {
            Some(at) if !self.is_deleted => {
                open.deleted.remove(at);
            }
            None if self.is_deleted => open.deleted.push(self.source.clone()),
            _ => {}
        }
        self.is_deleted = deleted.is_some();

        let mut edited = open.edited.shift_remove(&id).map(|version| version.clip);
        swap(&mut edited, &mut self.edited);
        if let Some(clip) = edited {
            open.edited.insert(id, Version { source: self.source.clone(), clip });
        }
    }
}

impl EditClips {
    fn run<'a>(project: &mut Project, changes: impl Iterator<Item = &'a mut ClipChange>) -> Result<Changes> {
        let open = project.parts.get_mut::<AnimationBank>()?.open_mut()?;
        let mut ids = BTreeSet::new();
        for change in changes {
            change.flip(open);
            ids.insert(change.source.id);
        }
        let doc = open.doc;
        // What is gone can't stay selected
        if open.selected.is_some() && open.selected().is_none() {
            open.selected = None;
            emit(project, ViewChange::Selection);
        }
        Ok(Changes { docs: vec![doc], ids: ChangedIds::These(ids.into_iter().collect()), reveal: None })
    }
}

impl Action for EditClips {
    fn apply(&mut self, project: &mut Project, _: bool) -> Result<Changes> {
        Self::run(project, self.changes.iter_mut())
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        Self::run(project, self.changes.iter_mut().rev())
    }

    fn describe(&self) -> Description {
        Description::new(self.name.clone())
    }
}

/// Another version of a listed clip.
fn versions(project: &Project, clips: Vec<(u32, Option<Arc<EditableClip>>)>) -> Result<Vec<ClipChange>> {
    let open = opened(project)?;
    let change =
        |(id, edited)| Ok(ClipChange { source: open.source(id)?.clone(), is_listed: true, is_deleted: false, edited });
    clips.into_iter().map(change).collect()
}

/// Gives a clip a new version, such as the result of an operation. `name` is that of the step.
pub fn edit_clip(project: &mut Project, clip: u32, edited: EditableClip, name: impl Into<String>) -> Result<Changes> {
    edit_clips(project, vec![(clip, edited)], name)
}

/// The same for several clips, in one step.
pub fn edit_clips(project: &mut Project, clips: Vec<(u32, EditableClip)>, name: impl Into<String>) -> Result<Changes> {
    let clips = clips.into_iter().map(|(id, clip)| (id, Some(Arc::new(clip)))).collect();
    let action = EditClips { changes: versions(project, clips)?, name: name.into() };
    project.execute(HISTORY, Box::new(action))
}

/// Where a clip goes.
#[derive(Debug, Clone)]
pub enum PutInto {
    /// In the place of the content of a clip.
    Clip(u32),
    /// A new clip in the anibnd of `template`. The name can be in either form.
    New { template: u32, name: String },
}

/// Changes clips and adds new ones in one step. Gives their ids.
pub fn put_clips(
    project: &mut Project,
    clips: Vec<(PutInto, EditableClip)>,
    name: impl Into<String>,
) -> Result<Vec<u32>> {
    let change = |(into, clip): (PutInto, EditableClip)| {
        let source = match into {
            PutInto::Clip(clip) => opened(project)?.source(clip)?.clone(),
            PutInto::New { template, name } => new_source(project, template, &name)?,
        };
        Ok(ClipChange { source, is_listed: true, is_deleted: false, edited: Some(Arc::new(clip)) })
    };
    let changes = clips.into_iter().map(change).collect::<Result<Vec<_>>>()?;
    let ids = changes.iter().map(|change| change.source.id).collect();
    project.execute(HISTORY, Box::new(EditClips { changes, name: name.into() }))?;
    Ok(ids)
}

/// Shows a version while it is dragged. The next edit, or [`Edit::cancel_live`], takes it back.
pub fn live_clip(project: &mut Project, clip: u32, edited: EditableClip) -> Result<Changes> {
    let changes = versions(project, vec![(clip, Some(Arc::new(edited)))])?;
    project.live(HISTORY, Box::new(EditClips { changes, name: String::new() }))
}

/// Drops the work on a clip. For a new clip that is what it was made with too, so it can't be reverted.
pub fn revert_clip(project: &mut Project, clip: u32) -> Result<Option<Changes>> {
    let open = opened(project)?;
    let source = open.source(clip)?;
    if source.is_new() || open.edited(clip).is_none() {
        return Ok(None);
    }
    let name = text(open, "ANIM_Action_Revert", &[&source.name]);
    let changes = versions(project, vec![(clip, None)])?;
    project.execute(HISTORY, Box::new(EditClips { changes, name })).map(Some)
}

/// Takes a clip out of the list, and out of its anibnd with the next export.
pub fn delete_clip(project: &mut Project, clip: u32) -> Result<Changes> {
    let open = opened(project)?;
    let source = open.source(clip)?.clone();
    let name = text(open, "ANIM_Action_Delete", &[&source.name]);
    project.execute(HISTORY, Box::new(EditClips { changes: vec![deletion(source)], name }))
}

fn deletion(source: Arc<ClipSource>) -> ClipChange {
    let is_deleted = !source.is_new();
    ClipChange { source, is_listed: false, is_deleted, edited: None }
}

/// Adds a clip under a new name, in the anibnd of `template`, and selects it. `name` gives the step's from that of the clip,
/// which is in the form of the game. Gives the new clip's id. An error says what is wrong with the new name.
pub fn add_clip(
    project: &mut Project,
    template: u32,
    new_name: &str,
    clip: Arc<EditableClip>,
    name: impl FnOnce(&str) -> String,
) -> Result<u32> {
    let source = new_source(project, template, new_name)?;
    let id = source.id;
    let name = name(&source.name);
    let change = ClipChange { source, is_listed: true, is_deleted: false, edited: Some(clip) };
    project.execute(HISTORY, Box::new(EditClips { changes: vec![change], name }))?;
    super::select_clip(project, Some(id))?;
    Ok(id)
}

/// Moves a clip to a new name: a new clip with its content, and the old one deleted, in one step. Selects it and gives its id.
pub fn rename_clip(project: &mut Project, clip: u32, new_name: &str, content: Arc<EditableClip>) -> Result<u32> {
    let source = new_source(project, clip, new_name)?;
    let open = opened(project)?;
    let old = open.source(clip)?.clone();
    let name = text(open, "ANIM_Action_Rename", &[&old.name, &source.name]);
    let id = source.id;
    let new = ClipChange { source, is_listed: true, is_deleted: false, edited: Some(content) };
    project.execute(HISTORY, Box::new(EditClips { changes: vec![new, deletion(old)], name }))?;
    super::select_clip(project, Some(id))?;
    Ok(id)
}

fn new_source(project: &Project, template: u32, name: &str) -> Result<Arc<ClipSource>> {
    let open = opened(project)?;
    let animation = open.new_id(name)?;
    let template = open.source(template)?;
    Ok(Arc::new(ClipSource::made_from(template, project.new_id(), open.character.format.game, animation)))
}

pub(super) fn text(open: &OpenCharacter, key: &str, names: &[&String]) -> String {
    let names: Vec<_> = names.iter().map(|name| *name as &dyn sb_settings::localization::Argument).collect();
    open.character.format.words.format(key, &names)
}
