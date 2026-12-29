//! Choosing a binder and a file of it, by a click, a link or an undo (`HavokCommandQueue.cs`, `HavokEditorView.ShowActionTarget`).

use sb_contract::event::{SettingsChanged, ViewChange};
use sb_contract::{AppError, DocId, Event, HistoryId, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_project::project_model::{FileEntry, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::names::first_part;
use super::outline;
use super::text;
use super::views::{emit, HavokEditorId, HavokViews};
use crate::bank::{file_name, is_behavior_graph, open_binder, open_file, Category, HavokBank, Shown, BEHAVIOR};
use crate::behavior_core::lock;
use crate::behavior_tools;
use crate::behavior_ui::{self, BehaviorContents};
use crate::doc_model::HavokDocs;
use crate::scripts;

pub(super) fn register(r: &mut Registry) {
    r.task("havok/view/show", |cx, args: ShowHavok| show(&cx, &args));
}

/// Shows a binder in a view, and a file of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ShowHavok {
    pub editor: HavokEditorId,
    pub view: u32,
    pub category: Category,
    pub binder: String,
    pub file: Option<HavokLinkTo>,
}

/// Which file of a binder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum HavokLinkTo {
    File {
        file: u32,
    },
    /// As it is in the binder, with its folder.
    Path {
        path: String,
    },
    /// The behavior graph with the animations of a character: that of all enemies if the binder has it, else its own.
    Graph {
        character: String,
    },
    /// Without its folder, and maybe without its extension.
    Name {
        name: String,
    },
}

impl ShowHavok {
    fn history(&self) -> HistoryId {
        HistoryId { editor: self.editor.id(), view: self.view }
    }
}

/// Makes the page start [`show`]. What is chosen is marked at once.
pub(crate) fn ask(project: &mut Project, view: HistoryId, asked: ShowHavok) -> Result<()> {
    choose(project, view, &asked)?;
    let state = project.parts.get_mut::<HavokViews>()?.get_mut(view)?;
    state.asked = Some(asked);
    state.tools.target = None;
    emit(project, view, ViewChange::Active);
    Ok(())
}

fn choose(project: &mut Project, view: HistoryId, wanted: &ShowHavok) -> Result<()> {
    let binder = VfsPath::new(&wanted.binder).map_err(|error| AppError::invalid(error.to_string()))?;
    let state = project.parts.get_mut::<HavokViews>()?.get_mut(view)?;
    let file = match wanted.file {
        Some(HavokLinkTo::File { file }) => Some(file),
        _ => None,
    };
    if state.category != Some(wanted.category) || state.binder.as_ref() != Some(&binder) || state.file != file {
        state.choose(wanted.category, Some(binder), file);
        project.take_back()?;
    }
    Ok(())
}

fn show(cx: &TaskContext, wanted: &ShowHavok) -> Result<()> {
    let view = wanted.history();
    if wanted.category.editor() != view.editor {
        return Err(AppError::invalid(format!("{} is in another editor", wanted.category)));
    }
    let turn = cx.edit(|project| {
        choose(project, view, wanted)?;
        let state = project.parts.get_mut::<HavokViews>()?.get_mut(view)?;
        state.asked = None;
        state.error = None;
        let turn = state.turn.clone();
        emit(project, view, ViewChange::Active);
        Ok(turn)
    })?;
    let _turn = lock(cx, &turn)?;
    let result = read(cx, view, wanted);
    cx.edit(|project| {
        let Ok(state) = project.parts.get_mut::<HavokViews>()?.get_mut(view) else { return Ok(()) };
        let mut target = None;
        // Unless the user went on to something else
        if state.binder.as_ref().is_some_and(|binder| binder.as_str() == wanted.binder) && state.asked.is_none() {
            match &result {
                Ok(Some(file)) => {
                    target = state.tools.target.take().filter(|(asked, _)| asked == wanted);
                    state.file = Some(*file);
                    if !state.picked.contains(file) {
                        state.picked = vec![*file];
                    }
                    if !matches!(wanted.file, Some(HavokLinkTo::File { .. })) {
                        state.jumps += 1;
                    }
                }
                Ok(None) => {}
                Err(error) => state.error = Some(error.clone()),
            }
        }
        outline::forget_closed(project);
        emit(project, view, ViewChange::Active);
        if let Some((_, target)) = target {
            behavior_tools::show_target(project, view.view, &target);
        }
        Ok(())
    })?;
    result.map(drop)
}

fn read(cx: &TaskContext, view: HistoryId, wanted: &ShowHavok) -> Result<Option<u32>> {
    let path = VfsPath::new(&wanted.binder).map_err(|error| AppError::invalid(error.to_string()))?;
    // A file of the binder that is shown already doesn't need the binder read again
    let is_open = cx.read(|project| {
        let bank = project.parts.get::<HavokBank>()?;
        let is_shown = bank.shown(view).is_some_and(|shown| shown.binder == path && shown.category == wanted.category);
        Ok(is_shown && matches!(wanted.file, Some(HavokLinkTo::File { .. } | HavokLinkTo::Path { .. })))
    })?;
    if !is_open {
        open_binder(cx, Some(view), wanted.category, &path)?;
    }
    cx.check()?;
    let Some(link) = &wanted.file else { return Ok(None) };
    let file = cx.read(|project| find(project, wanted, &path, link))?;
    open_file(cx, Some(view), file)?;
    Ok(Some(file))
}

fn find(project: &Project, wanted: &ShowHavok, path: &VfsPath, link: &HavokLinkTo) -> Result<u32> {
    let bank = project.parts.get::<HavokBank>()?;
    let binder = bank.binder(path).ok_or_else(|| AppError::not_loaded(format!("{path} was closed")))?;
    let same = |a: &str, b: &str| a.to_uppercase() == b.to_uppercase();
    let files = || binder.files(wanted.category);
    let (found, name) = match link {
        HavokLinkTo::File { file } => return Ok(*file),
        HavokLinkTo::Path { path } => (files().find(|file| *file.name == **path), path),
        HavokLinkTo::Graph { character } => {
            let graphs = || files().filter(|file| is_behavior_graph(&file.name));
            let named = |name: &str| graphs().find(|file| same(first_part(&file.name), name));
            let found = named("c9997").or_else(|| named(character)).or_else(|| graphs().next());
            let missing = || AppError::not_found(text(project, "HAVOK_Register_No_Behavior_File", &[character]));
            return found.map(|file| file.uid).ok_or_else(missing);
        }
        // By the whole name, or without the extension: the Map Editor calls the files of navmeshes n30_00_00_00_000100
        HavokLinkTo::Name { name } => {
            let whole = files().find(|file| same(file_name(&file.name), name));
            (whole.or_else(|| files().find(|file| same(first_part(&file.name), name))), name)
        }
    };
    let missing = || AppError::not_found(text(project, "HAVOK_Select_No_File", &[name, &binder.name]));
    found.map(|file| file.uid).ok_or_else(missing)
}

/// Follows a link, which is what comes after the editor's id, in the active view: `select/<category>/<binder>/<file>`, and
/// `select/<binder>/<file>` in the Behavior Editor. That one also has `event/<index>` and `variable/<index>` for the file that is
/// shown, `script/<name>/<line>` for its scripts, and `register/<character>/<id>,<id>…` for animations that need clips.
pub(crate) fn navigate(project: &mut Project, editor: &'static str, command: &[&str]) -> Result<()> {
    let unknown = || AppError::unsupported(format!("There is no \"{editor}/{}\"", command.join("/")));
    if let ["register", character, ids] = command {
        if editor == BEHAVIOR {
            return register_animations(project, character, ids);
        }
    }
    let (category, binder, file) = match command {
        ["event", index] if editor == BEHAVIOR => return show_name(project, BehaviorContents::Events, index),
        ["variable", index] if editor == BEHAVIOR => return show_name(project, BehaviorContents::Variables, index),
        ["script", name, line] if editor == BEHAVIOR => return scripts::navigate(project, name, line),
        ["select", binder, file, ..] if editor == BEHAVIOR => (Category::Behavior, *binder, *file),
        ["select", category, binder, file, ..] if editor != BEHAVIOR => (category.parse()?, *binder, *file),
        _ => return Err(unknown()),
    };
    if category.editor() != editor {
        return Err(unknown());
    }
    let view = project.parts.get::<HavokViews>()?.active(editor)?;
    let entry = binder_named(project, category, binder)?;
    // The filter would hide the binder
    let filter = project.shared.get::<Settings>().havok_editor.HavokEditor_FileList_Collision_Type_Filter;
    if category == Category::Map_Collision && !is_of_type(&entry.name, filter) {
        project.shared.update(|settings: &mut Settings| {
            settings.havok_editor.HavokEditor_FileList_Collision_Type_Filter = 0;
        });
        let key = "HavokEditor_FileList_Collision_Type_Filter".to_owned();
        project.emit(Event::SettingsChanged(SettingsChanged { keys: vec![key] }));
    }
    let asked = ShowHavok {
        editor: HavokEditorId::of(editor),
        view: view.view,
        category,
        binder: entry.path.to_string(),
        file: Some(HavokLinkTo::Name { name: file.to_owned() }),
    };
    ask(project, view, asked)
}

/// Shows the behavior of a character, with the dialog that adds clips for some of its animations.
fn register_animations(project: &mut Project, character: &str, ids: &str) -> Result<()> {
    let view = project.parts.get::<HavokViews>()?.active(BEHAVIOR)?;
    let binders = Category::Behavior.binders(&project.parts.get::<ProjectModel>()?.locator);
    let found = binders.iter().find(|binder| binder.name.eq_ignore_ascii_case(character));
    let missing = || AppError::not_found(text(project, "HAVOK_Register_No_Binder", &[character]));
    let entry = found.cloned().ok_or_else(missing)?;
    let asked = ShowHavok {
        editor: HavokEditorId::Behavior,
        view: view.view,
        category: Category::Behavior,
        binder: entry.path.to_string(),
        file: Some(HavokLinkTo::Graph { character: character.to_owned() }),
    };
    ask(project, view, asked)?;
    behavior_ui::ask_registration(project, view, entry.path.clone(), character, ids)
}

/// Shows another file of the binder that is shown.
pub(crate) fn show_file(project: &mut Project, view: HistoryId, file: u32) -> Result<()> {
    let state = project.parts.get::<HavokViews>()?.get(view)?;
    let (Some(category), Some(binder)) = (state.category, &state.binder) else { return Ok(()) };
    let asked = ShowHavok {
        editor: HavokEditorId::of(view.editor),
        view: view.view,
        category,
        binder: binder.to_string(),
        file: Some(HavokLinkTo::File { file }),
    };
    ask(project, view, asked)
}

fn show_name(project: &mut Project, contents: BehaviorContents, index: &str) -> Result<()> {
    let index = index.parse().map_err(|_| AppError::invalid(format!("\"{index}\" is no index")))?;
    let view = project.parts.get::<HavokViews>()?.active(BEHAVIOR)?;
    behavior_ui::show_name(project, view.view, contents, index)
}

fn binder_named(project: &Project, category: Category, name: &str) -> Result<FileEntry> {
    let binders = category.binders(&project.parts.get::<ProjectModel>()?.locator);
    let found = binders.iter().find(|binder| binder.name.to_uppercase() == name.to_uppercase());
    found.cloned().ok_or_else(|| AppError::not_found(text(project, "HAVOK_Select_No_Binder", &[name])))
}

/// Whether a binder with collisions is of the type that the setting has: all, low, high or fall protection.
pub(super) fn is_of_type(binder: &str, setting: i32) -> bool {
    match setting {
        1 => binder.starts_with('l'),
        2 => binder.starts_with('h'),
        3 => binder.starts_with('f'),
        _ => true,
    }
}

/// Before the page hears of an undo or redo, the view shows the file or the binder that it changed.
pub(crate) fn show_step(project: &mut Project, view: HistoryId, docs: &[DocId]) {
    if let Some(doc) = docs.first().filter(|doc| !scripts::show_step(project, view, **doc)) {
        show_doc(project, view, *doc);
    }
}

/// Selects objects that an edit or an undo changed, in the file that has the first of them.
pub(crate) fn reveal(project: &mut Project, view: HistoryId, objects: &[u32]) {
    let found = |project: &Project| {
        let docs = project.parts.get::<HavokDocs>().ok()?;
        objects.iter().find_map(|uid| docs.find(*uid)).map(|(doc, object)| (doc.id, object))
    };
    if let Some((doc, object)) = found(project) {
        show_doc(project, view, doc);
        if !behavior_ui::reveal(project, view, object) {
            outline::select_object(project, view, object);
        }
    }
}

/// Shows an open file, or a binder by the document of its list.
fn show_doc(project: &mut Project, view: HistoryId, doc: DocId) {
    let Ok(bank) = project.parts.get::<HavokBank>() else { return };
    let (binder, file) = match bank.binders().find(|binder| binder.id == doc) {
        Some(binder) => (binder, None),
        None => match bank.file_of(doc) {
            Some((binder, file)) => (binder, Some(file)),
            None => return,
        },
    };
    let Ok(state) = project.parts.get::<HavokViews>().and_then(|views| views.get(view)) else { return };
    let uid = file.map(|file| file.uid);
    if state.binder.as_ref() == Some(&binder.path) && (uid.is_none() || uid == state.file) {
        return;
    }
    let message = match file {
        Some(file) => text(project, "HAVOK_Undo_Showing_File", &[file_name(&file.name), &binder.name]),
        None => text(project, "HAVOK_Undo_Showing_Binder", &[&binder.name]),
    };
    let category = match view.editor {
        BEHAVIOR => Category::Behavior,
        // Bloodborne has animations and behaviors in one binder
        _ if binder.category == Category::Behavior => Category::Animation,
        _ => binder.category,
    };
    let shown = Shown { category, binder: binder.path.clone(), file: uid };
    tracing::info!("{message}");
    let Ok(views) = project.parts.get_mut::<HavokViews>() else { return };
    if let Ok(state) = views.get_mut(view) {
        state.choose(category, Some(shown.binder.clone()), uid);
        state.jumps += 1;
    }
    if let Ok(bank) = project.parts.get_mut::<HavokBank>() {
        bank.show(view, Some(shown));
    }
    emit(project, view, ViewChange::Active);
}

/// Follows a link to a document that has already been read. Keep the
/// loaded file in use while another view opens a binder. An optional
/// node is a place in the current behavior graph.
pub fn select_loaded(
    project: &mut Project,
    view: HistoryId,
    category: Category,
    file: u32,
    node: Option<&crate::doc_model::Place>,
) -> Result<()> {
    let binder = project.parts.get::<HavokBank>()?.file(file)?.0;
    if category.editor() != view.editor
        || binder.doc(file).is_none()
        || !binder.files(category).any(|entry| entry.uid == file)
        || (node.is_some() && category != Category::Behavior)
    {
        return Err(AppError::not_found("The open Havok file isn't in this editor"));
    }
    let path = binder.path.clone();
    let wanted = ShowHavok {
        editor: HavokEditorId::of(view.editor),
        view: view.view,
        category,
        binder: path.to_string(),
        file: Some(HavokLinkTo::File { file }),
    };
    choose(project, view, &wanted)?;
    let state = project.parts.get_mut::<HavokViews>()?.get_mut(view)?;
    state.asked = None;
    state.error = None;
    state.tools.target = None;
    state.picked = vec![file];
    project.parts.get_mut::<HavokBank>()?.show(view, Some(Shown { category, binder: path, file: Some(file) }));
    outline::forget_closed(project);
    emit(project, view, ViewChange::Active);
    if let Some(place) = node {
        behavior_ui::navigate(project, view.view, place)?;
    }
    Ok(())
}
