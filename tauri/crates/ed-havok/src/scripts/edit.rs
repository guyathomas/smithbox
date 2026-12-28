//! Changing a script's text. Each change is a step of the view that it was made in, as the lists of all views show the same scripts.

use std::mem::swap;
use std::sync::Arc;

use sb_contract::event::ViewChange;
use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, HistoryId, Project, Registry, Result};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::bank::{said, Paired};
use super::view::OfBehaviorScript;
use super::{Annotations, ScriptText, Scripts};
use crate::bank::BEHAVIOR;
use crate::editor_ui::{emit, text, HavokViews};

pub(super) fn register(r: &mut Registry) {
    r.edit("behavior/script/apply", |project, args: ApplyBehaviorScript| apply(project, args));
    r.edit("behavior/script/revert", |project, args: OfBehaviorScript| {
        let script = project.parts.get::<Scripts>()?.get(args.script)?;
        let (step, saved) = (said(project, "HAVOK_Script_Revert_Step", script), script.saved.clone());
        set(project, args, step, saved).map(drop)
    });
    r.edit("behavior/script/name-official", |project, args: OfBehaviorScript| name_official(project, args));
}

/// Gives a script the text that was typed, as one step.
#[derive(Debug, Clone, Deserialize, TS)]
struct ApplyBehaviorScript {
    view: u32,
    script: DocId,
    text: String,
    /// Of the script, when the text was typed.
    revision: u32,
    /// It was typed over the text that was applied just before, too.
    follows: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct AppliedBehaviorScript {
    /// Not so when it is what the script has.
    is_changed: bool,
    /// Of the script, afterwards.
    revision: u32,
}

fn apply(project: &mut Project, args: ApplyBehaviorScript) -> Result<AppliedBehaviorScript> {
    let of = OfBehaviorScript { view: args.view, script: args.script };
    let script = project.parts.get::<Scripts>()?.get(args.script)?;
    let last = project.parts.get::<HavokViews>()?.get(of.history())?.script.applied;
    if script.revision != args.revision && !(args.follows && last == Some((args.script, script.revision))) {
        return Err(AppError::conflict(said(project, "HAVOK_Script_Outdated", script)));
    }
    let step = said(project, "HAVOK_Script_Edit_Step", script);
    let new = ScriptText::new(args.text.replace("\r\n", "\n"));
    let is_changed = set(project, of, step, Arc::new(new))?;
    let revision = project.parts.get::<Scripts>()?.get(args.script)?.revision;
    project.parts.get_mut::<HavokViews>()?.get_mut(of.history())?.script.applied = Some((args.script, revision));
    Ok(AppliedBehaviorScript { is_changed, revision })
}

/// The answer is how many strings were replaced.
fn name_official(project: &mut Project, args: OfBehaviorScript) -> Result<usize> {
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let script = project.parts.get::<Scripts>()?.get(args.script)?;
    let named = Annotations::of(game).and_then(|names| names.replace_official_names(script.text.as_str()));
    let Some((new, count)) = named else { return Ok(0) };
    let name = script.name.clone();
    let step = said(project, "HAVOK_Script_Name_Official_Step", script);
    set(project, args, step, Arc::new(ScriptText::new(new)))?;
    tracing::info!("{}", text(project, "HAVOK_Script_Name_Official_Log", &[&count.to_string(), &name]));
    Ok(count)
}

/// Apply an independent edit. A pending revision from a webview must
/// not be allowed to follow this edit and overwrite the new text.
pub fn set_text(project: &mut Project, view: u32, script: DocId, text: String) -> Result<bool> {
    let of = OfBehaviorScript { view, script };
    project.parts.get::<HavokViews>()?.get(of.history())?;
    let source = project.parts.get::<Scripts>()?.get(script)?;
    let step = said(project, "HAVOK_Script_Edit_Step", source);
    set(project, of, step, Arc::new(ScriptText::new(text)))
}

/// `false` when it has that text already.
fn set(project: &mut Project, of: OfBehaviorScript, name: String, new: Arc<ScriptText>) -> Result<bool> {
    project.take_back()?;
    if project.parts.get::<Scripts>()?.get(of.script)?.text.as_str() == new.as_str() {
        return Ok(false);
    }
    project.execute(of.history(), Box::new(SetText { name, script: of.script, other: new }))?;
    Ok(true)
}

struct SetText {
    name: String,
    script: DocId,
    other: Arc<ScriptText>,
}

impl Action for SetText {
    fn apply(&mut self, project: &mut Project, _: bool) -> Result<Changes> {
        self.undo(project)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let script = project.parts.get_mut::<Scripts>()?.get_mut(self.script)?;
        swap(&mut script.text, &mut self.other);
        script.revision += 1;
        Ok(Changes { docs: vec![self.script], ids: ChangedIds::These(Vec::new()), reveal: None })
    }

    fn describe(&self) -> Description {
        Description::new(self.name.clone())
    }
}

/// After an undo or redo that changed a script: the view shows it, when it belongs to its behavior. `false` for another document.
pub(crate) fn show_step(project: &mut Project, view: HistoryId, doc: DocId) -> bool {
    let Ok(scripts) = project.parts.get::<Scripts>() else { return false };
    let Ok(script) = scripts.get(doc) else { return false };
    let path = script.path.clone();
    let paired = Paired::of(project, view.view);
    if view.editor == BEHAVIOR && paired.is_ok_and(|paired| paired.entries.iter().any(|entry| entry.path == path)) {
        if let Ok(state) = project.parts.get_mut::<HavokViews>().and_then(|views| views.get_mut(view)) {
            state.script.path = Some(path);
        }
        emit(project, view, ViewChange::Filter);
    } else {
        // Nothing on the screen tells what happened
        tracing::info!("{}", said(project, "HAVOK_Script_Undo_Elsewhere", script));
    }
    true
}
