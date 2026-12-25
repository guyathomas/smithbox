//! What the Script window of a view shows (`HavokScriptView.cs`).

use sb_contract::event::ViewChange;
use sb_contract::{AppError, DocId, HistoryId, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::bank::Paired;
use super::{check, Companion, ScriptCheck, Scripts};
use crate::bank::{file_name, BEHAVIOR};
use crate::behavior_ui::OfBehaviorView;
use crate::editor_ui::{emit, HavokViews};

pub(super) fn register(r: &mut Registry) {
    r.query("behavior/scripts", |project, args: OfBehaviorView| info(project, args.view));
    r.query("behavior/script", |project, args: OfBehaviorScript| text_of(project, args.script));
    r.edit("behavior/script/show", |project, args: ShowBehaviorScript| {
        show(project, args.view, &args.path, args.line, args.from)
    });
    r.edit("behavior/script/back", |project, args: OfBehaviorView| back(project, args.view));
    r.task("behavior/script/check", |cx, args: OfBehaviorScript| run_check(&cx, args));
}

/// A script that was read, in the window of a view.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub(super) struct OfBehaviorScript {
    pub view: u32,
    pub script: DocId,
}

impl OfBehaviorScript {
    pub fn history(self) -> HistoryId {
        HistoryId { editor: BEHAVIOR, view: self.view }
    }
}

/// So many places are remembered.
const MOST: usize = 100;

/// The Script window of a view.
#[derive(Debug, Default)]
pub(crate) struct ScriptView {
    /// Of another behavior when that was shown before. Then the first of the scripts is shown.
    pub(super) path: Option<VfsPath>,
    jump: Option<ScriptJump>,
    jumps: u32,
    /// Where the jumps came from.
    back: Vec<(VfsPath, Option<u32>)>,
    /// The script that was edited last, with its revision afterwards.
    pub(super) applied: Option<(DocId, u32)>,
}

/// A line to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub struct ScriptJump {
    /// From 0.
    pub line: u32,
    /// Another for each jump, so that a line can be shown twice.
    pub number: u32,
}

/// The scripts that go with the behavior of a view. It changes with every `view-changed`, and with the scripts.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BehaviorScripts {
    scripts: Vec<BehaviorScriptItem>,
    /// The place in `scripts` of the one that is shown.
    shown: usize,
    jump: Option<ScriptJump>,
    can_go_back: bool,
    /// Set while `behavior/scripts/load` has something to read: for which file.
    unread: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BehaviorScriptItem {
    path: String,
    name: String,
    /// Null until it is read, and when it can't be.
    script: Option<DocId>,
    error: Option<String>,
    is_unsaved: bool,
}

/// The place in the scripts of the one that a view shows.
fn shown_in(state: &ScriptView, paired: &Paired) -> usize {
    let shown = state.path.as_ref().and_then(|path| paired.entries.iter().position(|entry| entry.path == *path));
    shown.unwrap_or_default()
}

fn info(project: &Project, view: u32) -> Result<BehaviorScripts> {
    let paired = Paired::of(project, view)?;
    let view = project.parts.get::<HavokViews>()?.get(HistoryId { editor: BEHAVIOR, view })?;
    let state = &view.script;
    let is_known = |path: &VfsPath| paired.entries.iter().any(|entry| entry.path == *path);
    let item = |path: &VfsPath| {
        let script = paired.get(path);
        let error = script.and_then(|script| script.error.clone());
        let doc = script.filter(|script| script.error.is_none()).map(|script| script.doc);
        BehaviorScriptItem {
            path: path.to_string(),
            name: file_name(path.as_str()).to_owned(),
            script: doc,
            error,
            is_unsaved: doc.is_some_and(|doc| project.documents().is_unsaved(doc)),
        }
    };
    Ok(BehaviorScripts {
        shown: shown_in(state, &paired),
        jump: state.jump.filter(|_| state.path.as_ref().is_some_and(is_known)),
        can_go_back: state.back.iter().any(|(path, _)| is_known(path)),
        unread: view.file().filter(|_| !paired.is_read()),
        scripts: paired.entries.iter().map(|entry| item(&entry.path)).collect(),
    })
}

/// The text of a script, with what the window says about it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BehaviorScriptText {
    script: DocId,
    name: String,
    text: String,
    revision: u32,
    from_project: bool,
    /// The file has the source, and no bytecode.
    is_text: bool,
    is_annotated: bool,
    /// Each with its line, from 0.
    functions: Vec<BehaviorScriptFunction>,
    /// How many Japanese names `behavior/script/name-official` would replace.
    official_names: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
struct BehaviorScriptFunction {
    name: String,
    line: usize,
}

/// Null when it is closed.
fn text_of(project: &Project, script: DocId) -> Result<Option<BehaviorScriptText>> {
    let Ok(script) = project.parts.get::<Scripts>().and_then(|scripts| scripts.get(script)) else { return Ok(None) };
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let function = |(name, line): &(String, usize)| BehaviorScriptFunction { name: name.clone(), line: *line };
    Ok(Some(BehaviorScriptText {
        script: script.doc,
        name: script.name.clone(),
        text: script.text.as_str().to_owned(),
        revision: script.revision,
        from_project: script.from_project,
        is_text: script.is_text,
        is_annotated: script.is_annotated,
        functions: script.text.functions().iter().map(function).collect(),
        official_names: script.text.official_names(game),
    }))
}

/// Shows a script, and a line of it.
#[derive(Debug, Clone, Deserialize, TS)]
struct ShowBehaviorScript {
    view: u32,
    path: String,
    /// From 0. Null leaves the caret where it was in that script.
    line: Option<u32>,
    /// The line of the caret now, to come back to.
    from: Option<u32>,
}

fn show(project: &mut Project, view: u32, path: &str, line: Option<u32>, from: Option<u32>) -> Result<()> {
    let paired = Paired::of(project, view)?;
    let entry = paired.entries.iter().find(|entry| entry.path.as_str() == path);
    let entry = entry.ok_or_else(|| AppError::not_found(format!("No script {path} goes with this behavior")))?;
    let path = entry.path.clone();
    let history = HistoryId { editor: BEHAVIOR, view };
    let at = shown_in(&project.parts.get::<HavokViews>()?.get(history)?.script, &paired);
    let before = paired.entries[at].path.clone();
    let state = &mut project.parts.get_mut::<HavokViews>()?.get_mut(history)?.script;
    state.back.push((before, from.or(state.jump.map(|jump| jump.line))));
    if state.back.len() > MOST {
        state.back.remove(0);
    }
    state.go(path, line);
    emit(project, history, ViewChange::Filter);
    Ok(())
}

impl ScriptView {
    fn go(&mut self, path: VfsPath, line: Option<u32>) {
        self.path = Some(path);
        self.jumps = self.jumps.wrapping_add(1);
        self.jump = line.map(|line| ScriptJump { line, number: self.jumps });
    }
}

/// Goes back to where the last jump came from. Scripts of another behavior are passed over.
fn back(project: &mut Project, view: u32) -> Result<()> {
    let known: Vec<_> = Paired::of(project, view)?.entries.into_iter().map(|entry| entry.path.clone()).collect();
    let history = HistoryId { editor: BEHAVIOR, view };
    let state = &mut project.parts.get_mut::<HavokViews>()?.get_mut(history)?.script;
    while let Some((path, line)) = state.back.pop() {
        if known.contains(&path) {
            state.go(path, line);
            break;
        }
    }
    emit(project, history, ViewChange::Filter);
    Ok(())
}

/// `behavior/script/<name>/<line>`, the line from 1: shows it in the active view.
pub(crate) fn navigate(project: &mut Project, name: &str, line: &str) -> Result<()> {
    let line = line.parse::<u32>().ok().and_then(|line| line.checked_sub(1));
    let line = line.ok_or_else(|| AppError::invalid("A link to a script needs a line"))?;
    let view = project.parts.get::<HavokViews>()?.active(BEHAVIOR)?.view;
    let entries = Paired::of(project, view)?.entries;
    let found = entries.iter().find(|entry| file_name(entry.path.as_str()).eq_ignore_ascii_case(name));
    let found = found.ok_or_else(|| AppError::not_found(format!("No script {name} goes with this behavior")))?;
    show(project, view, found.path.as_str(), Some(line), None)
}

/// The result of a check, and the text that it is for.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
struct CheckedBehaviorScript {
    script: DocId,
    revision: u32,
    #[serde(flatten)]
    check: ScriptCheck,
}

fn run_check(cx: &TaskContext, args: OfBehaviorScript) -> Result<CheckedBehaviorScript> {
    let (name, text, revision, companions) = cx.read(|project| {
        let script = project.parts.get::<Scripts>()?.get(args.script)?;
        let paired = Paired::of(project, args.view)?;
        let others = paired.read().filter(|other| other.doc != script.doc);
        let companions: Vec<_> = others.map(|other| (other.name.clone(), other.text.clone())).collect();
        Ok((script.name.clone(), script.text.clone(), script.revision, companions))
    })?;
    let words = cx.shared().get::<Localization>();
    cx.message(words.format("HAVOK_Script_Checking_Name", &[&name]));
    let companions: Vec<_> =
        companions.into_iter().map(|(name, text)| Companion { name, text: text.as_str().to_owned() }).collect();
    let check = check(&words, &name, text.as_str(), &companions);
    Ok(CheckedBehaviorScript { script: args.script, revision, check })
}
