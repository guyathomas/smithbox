//! What each view of the two editors has chosen (`HavokViewHandler.cs`, `HavokSelection.cs`).

use std::collections::BTreeMap;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_containers::DcxType;
use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::{AppError, DocId, Event, HistoryId, Part, Project, ProjectType, Registry, Result};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{ProjectFiles, VfsPath};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::names::{bare_name, is_havok_file};
use super::outline::{Node, OutlineState};
use super::rows::RowIds;
use super::show::ShowHavok;
use super::Search;
use crate::bank::{is_behavior_graph, BinderEntry, Category, Clipboard, HavokBank, BEHAVIOR, HAVOK};
use crate::behavior_core::{behavior_binders, BehaviorFiles, IndexProgress};
use crate::behavior_tools::ToolState;
use crate::behavior_ui::{BehaviorState, NameRow, Registration};
use crate::properties_ui::PartIds;
use crate::scripts::ScriptView;

pub(super) fn register(r: &mut Registry) {
    r.query("havok/views", |project, args: OfHavokEditor| {
        let views = project.parts.get::<HavokViews>()?;
        Ok(views.open_views(args.editor.id()).map(|(view, _)| view).collect::<Vec<_>>())
    });
    r.edit("havok/view/open", |project, args: OfHavokEditor| HavokViews::open(project, args.editor.id()));
    r.edit("havok/view/close", |project, args: OfHavokView| HavokViews::close(project, args.history()));
    r.edit("havok/view/activate", |project, args: OfHavokView| {
        let views = project.parts.get_mut::<HavokViews>()?;
        views.get(args.history())?;
        let active = &mut views.of_mut(args.history().editor)?.active;
        if *active != args.view {
            *active = args.view;
            if args.history().editor == BEHAVIOR {
                emit(project, args.history(), ViewChange::Active);
            }
        }
        Ok(())
    });
    r.edit("havok/view/category", |project, args: ChooseCategory| {
        choose_category(project, HistoryId { editor: HAVOK, view: args.view }, args.category)
    });
    r.query("havok/view/info", |project, args: OfHavokView| info(project, args.history()));
}

/// The two editors of Havok files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum HavokEditorId {
    #[serde(rename = "hkx")]
    Havok,
    #[serde(rename = "behavior")]
    Behavior,
}

impl HavokEditorId {
    pub fn id(self) -> &'static str {
        match self {
            Self::Havok => HAVOK,
            Self::Behavior => BEHAVIOR,
        }
    }

    pub(super) fn of(editor: &str) -> Self {
        if editor == BEHAVIOR {
            Self::Behavior
        } else {
            Self::Havok
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfHavokEditor {
    pub editor: HavokEditorId,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfHavokView {
    pub editor: HavokEditorId,
    pub view: u32,
}

impl OfHavokView {
    pub fn history(self) -> HistoryId {
        HistoryId { editor: self.editor.id(), view: self.view }
    }
}

/// The category of a view of the Havok Editor. The Behavior Editor has one.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "ChooseHavokCategory")]
struct ChooseCategory {
    view: u32,
    category: Category,
}

/// The views of both editors, and what they share.
#[derive(Debug, Default)]
pub struct HavokViews {
    editors: BTreeMap<&'static str, Views>,
    pub(super) clipboard: Option<Clipboard>,
    pub(super) binder_rows: RowIds<VfsPath>,
    /// Of the files of all binders with behaviors: a binder and the name of a file in it.
    pub(super) behavior_rows: RowIds<(VfsPath, Arc<str>)>,
    /// Also those of the outline of a behavior.
    pub(crate) outline_rows: RowIds<Node>,
    pub(crate) name_rows: RowIds<NameRow>,
    pub(crate) parts: PartIds,
}

impl Part for HavokViews {}

/// A closed view leaves a gap, which the next new one takes.
#[derive(Debug)]
struct Views {
    views: Vec<Option<HavokView>>,
    active: u32,
}

/// What a view has chosen, also before it is read and when it can't be.
#[derive(Debug, Default)]
pub struct HavokView {
    pub(super) category: Option<Category>,
    pub(super) binder: Option<VfsPath>,
    pub(super) file: Option<u32>,
    /// The files that the commands of the list are for, the shown one among them.
    pub(super) picked: Vec<u32>,
    /// Why the binder or the file can't be read.
    pub(super) error: Option<AppError>,
    /// The page has to start the task for this. A click or a link can't do it, because files are read for it.
    pub(super) asked: Option<ShowHavok>,
    /// Goes up when something else than a click chose the file, so that the lists show where it is.
    pub(super) jumps: u32,
    pub(super) outline: OutlineState,
    pub(crate) behavior: BehaviorState,
    pub(crate) registration: Option<Registration>,
    pub(crate) script: ScriptView,
    pub(crate) tools: ToolState,
    /// The search above the properties. It stays when another file is chosen, as in C#.
    pub(crate) properties: Search,
    /// Held while something is read for the view, so that a task that was cancelled can't come after the next one.
    pub(super) turn: Arc<Mutex<()>>,
}

impl HavokView {
    fn new(editor: &str) -> Self {
        Self { category: (editor == BEHAVIOR).then_some(Category::Behavior), ..Self::default() }
    }

    pub fn category(&self) -> Option<Category> {
        self.category
    }

    pub fn file(&self) -> Option<u32> {
        self.file
    }

    /// May be selected before an individual behavior file is opened.
    pub(crate) fn binder_path(&self) -> Option<&VfsPath> {
        self.binder.as_ref()
    }

    pub(crate) fn error(&self) -> Option<AppError> {
        self.error.clone()
    }

    /// Nothing of the file that was shown is chosen any more.
    pub(super) fn choose(&mut self, category: Category, binder: Option<VfsPath>, file: Option<u32>) {
        self.category = Some(category);
        self.registration = self.registration.take().filter(|asked| Some(&asked.binder) == binder.as_ref());
        self.binder = binder;
        self.file = file;
        self.picked = file.into_iter().collect();
        self.error = None;
        self.asked = None;
        self.outline = OutlineState::default();
        self.behavior = BehaviorState::default();
    }
}

fn closed() -> AppError {
    AppError::not_found("The view is closed")
}

impl HavokViews {
    /// All views of an editor show nothing, as when it was loaded.
    pub(crate) fn reset(project: &mut Project, editor: &'static str) -> Result<()> {
        let all = project.parts.get_or_default::<Self>();
        let views =
            all.editors.entry(editor).or_insert_with(|| Views { views: vec![Some(HavokView::new(editor))], active: 0 });
        views.views.iter_mut().flatten().for_each(|view| *view = HavokView::new(editor));
        Self::announce(project, editor);
        Ok(())
    }

    fn of(&self, editor: &str) -> Result<&Views> {
        self.editors.get(editor).ok_or_else(|| AppError::not_loaded(format!("The editor {editor} isn't loaded")))
    }

    fn of_mut(&mut self, editor: &str) -> Result<&mut Views> {
        self.editors.get_mut(editor).ok_or_else(|| AppError::not_loaded(format!("The editor {editor} isn't loaded")))
    }

    /// `NotFound` when it is closed.
    pub fn get(&self, view: HistoryId) -> Result<&HavokView> {
        self.of(view.editor)?.views.get(view.view as usize).and_then(Option::as_ref).ok_or_else(closed)
    }

    pub(crate) fn get_mut(&mut self, view: HistoryId) -> Result<&mut HavokView> {
        self.of_mut(view.editor)?.views.get_mut(view.view as usize).and_then(Option::as_mut).ok_or_else(closed)
    }

    /// The numbers of the open views.
    pub fn open_views(&self, editor: &str) -> impl Iterator<Item = (u32, &HavokView)> {
        let views = self.editors.get(editor).map(|views| views.views.as_slice()).unwrap_or_default();
        (0..).zip(views).filter_map(|(number, view)| Some((number, view.as_ref()?)))
    }

    pub fn active(&self, editor: &'static str) -> Result<HistoryId> {
        Ok(HistoryId { editor, view: self.of(editor)?.active })
    }

    /// The document of the file that a view shows, once it is read.
    pub fn doc(project: &Project, view: HistoryId) -> Option<DocId> {
        let file = project.parts.get::<Self>().ok()?.get(view).ok()?.file?;
        let (binder, _) = project.parts.get::<HavokBank>().ok()?.file(file).ok()?;
        binder.doc(file)
    }

    /// The files that the commands of the list are for, in the order of the binder.
    pub(super) fn picked(project: &Project, view: HistoryId) -> Result<Vec<u32>> {
        let state = project.parts.get::<Self>()?.get(view)?;
        let bank = project.parts.get::<HavokBank>()?;
        let binder = state.binder.as_ref().and_then(|binder| bank.binder(binder));
        let files = binder.into_iter().flat_map(|binder| binder.all_files()).map(|file| file.uid);
        Ok(files.filter(|file| state.picked.contains(file)).collect())
    }

    /// The new view is the active one.
    fn open(project: &mut Project, editor: &'static str) -> Result<u32> {
        let views = project.parts.get_mut::<Self>()?.of_mut(editor)?;
        let free = views.views.iter().position(Option::is_none).unwrap_or(views.views.len());
        if free == views.views.len() {
            views.views.push(None);
        }
        views.views[free] = Some(HavokView::new(editor));
        views.active = free as u32;
        emit(project, HistoryId { editor, view: free as u32 }, ViewChange::Opened);
        Ok(free as u32)
    }

    /// The last one can't be closed. What was done in the view can't be undone any more.
    fn close(project: &mut Project, view: HistoryId) -> Result<()> {
        let all = project.parts.get_mut::<Self>()?;
        all.get(view)?;
        if all.open_views(view.editor).count() < 2 {
            return Err(AppError::refused("The last view stays open"));
        }
        let views = all.of_mut(view.editor)?;
        views.views[view.view as usize] = None;
        if views.active == view.view {
            views.active = views.views.iter().rposition(Option::is_some).unwrap_or_default() as u32;
        }
        project.forget(view)?;
        HavokBank::hide(project, view)?;
        emit(project, view, ViewChange::Closed);
        Ok(())
    }

    pub(crate) fn search_properties(project: &mut Project, view: HistoryId, search: Search) -> Result<()> {
        let state = project.parts.get_mut::<Self>()?.get_mut(view)?;
        if state.properties != search {
            state.properties = search;
            emit(project, view, ViewChange::Filter);
        }
        Ok(())
    }

    /// Something that all views of an editor show is another.
    pub(crate) fn announce(project: &Project, editor: &'static str) {
        let Ok(views) = project.parts.get::<Self>() else { return };
        for (view, _) in views.open_views(editor) {
            emit(project, HistoryId { editor, view }, ViewChange::Active);
        }
    }
}

pub(crate) fn emit(project: &Project, view: HistoryId, change: ViewChange) {
    let HistoryId { editor, view } = view;
    project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor: editor.to_owned(), view, change }));
}

fn choose_category(project: &mut Project, view: HistoryId, category: Category) -> Result<()> {
    if category.editor() != view.editor {
        return Err(AppError::invalid(format!("{category} is in another editor")));
    }
    let state = project.parts.get_mut::<HavokViews>()?.get_mut(view)?;
    if state.category == Some(category) {
        return Ok(());
    }
    state.choose(category, None, None);
    project.take_back()?;
    HavokBank::hide(project, view)?;
    emit(project, view, ViewChange::Active);
    Ok(())
}

/// What the panels of a view show of it. It changes with every `view-changed` of the view, with the files in the binder and
/// when files are saved.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "HavokViewInfo")]
struct ViewInfo {
    category: Option<Category>,
    binder: Option<BinderInfo>,
    file: Option<FileInfo>,
    picked: Vec<u32>,
    /// How many of these are compressed.
    compressed: usize,
    /// How many files the binder has that aren't listed.
    hidden: usize,
    error: Option<AppError>,
    /// The page has to start `havok/view/show` with this.
    asked: Option<ShowHavok>,
    can_paste: bool,
    jumps: u32,
    /// Whether `havok/files/compare` has something to do for the colours of the files.
    needs_statuses: bool,
    /// How files can be compressed.
    #[ts(type = "Array<string>")]
    compressions: Vec<DcxType>,
    /// How many binders with behaviors are known. Only in the Behavior Editor.
    index: Option<Indexed>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "HavokBinderInfo")]
struct BinderInfo {
    path: String,
    name: String,
    /// Its row in `havok/binders`.
    row: u32,
    /// The document of its list of files. Null until it is read.
    doc: Option<DocId>,
    /// A file of its own. Nothing can be added to it or taken from it.
    is_loose: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "HavokFileInfo")]
struct FileInfo {
    file: u32,
    /// In the list of the editor.
    row: u32,
    /// Without its folder and extension.
    name: String,
    path: String,
    /// Null until it is read.
    doc: Option<DocId>,
    is_behavior: bool,
}

#[derive(Debug, Clone, Copy, Serialize, TS)]
#[ts(rename = "HavokBehaviorsIndexed")]
struct Indexed {
    done: usize,
    total: usize,
}

/// `HavokFileView.SelectableDCXTypes`.
const COMPRESSIONS: [DcxType; 8] = [
    DcxType::DcxEdge,
    DcxType::DcxDflt10000_24_9,
    DcxType::DcxDflt10000_44_9,
    DcxType::DcxDflt11000_44_8,
    DcxType::DcxDflt11000_44_9,
    DcxType::DcxDflt11000_44_9_15,
    DcxType::DcxKrak,
    DcxType::DcxKrakMax,
];

/// Those that the game can read (`ParamSaveCompression.IsReadBy`).
pub(super) fn compressions(game: ProjectType) -> Vec<DcxType> {
    let is_read = |kind: &DcxType| *kind != DcxType::DcxKrakMax || !matches!(game, ProjectType::ER | ProjectType::SDT);
    COMPRESSIONS.into_iter().filter(is_read).collect()
}

/// The binders whose files have to be compared with the game's before their colours are known.
pub(super) fn without_statuses(project: &Project, view: HistoryId) -> Result<Vec<VfsPath>> {
    let (bank, files) = (project.parts.get::<HavokBank>()?, project.parts.get::<ProjectFiles>()?);
    let needs = |binder: &VfsPath| bank.needs_statuses(files, binder);
    if view.editor == BEHAVIOR {
        return Ok(behavior_binders(project)?.into_iter().map(|binder| binder.path.clone()).filter(needs).collect());
    }
    let binder = &project.parts.get::<HavokViews>()?.get(view)?.binder;
    Ok(binder.iter().filter(|binder| needs(binder)).cloned().collect())
}

fn info(project: &Project, view: HistoryId) -> Result<ViewInfo> {
    let views = project.parts.get::<HavokViews>()?;
    let (state, bank) = (views.get(view)?, project.parts.get::<HavokBank>()?);
    let model = project.parts.get::<ProjectModel>()?;
    let open = state.binder.as_ref().and_then(|binder| bank.binder(binder));
    let entry = |file: u32| open.and_then(|binder| binder.file(file));
    let picked = HavokViews::picked(project, view)?;
    let binder = state.binder.as_ref().map(|path| BinderInfo {
        path: path.to_string(),
        row: views.binder_rows.id(project, path),
        name: open.map_or_else(
            || model.locator.find(path).map(|entry| entry.name.clone()).unwrap_or_default(),
            |binder| binder.name.clone(),
        ),
        doc: open.map(|binder| binder.id),
        is_loose: open.is_some_and(|binder| binder.is_loose()),
    });
    let row = |file: &BinderEntry| match open.filter(|_| view.editor == BEHAVIOR) {
        Some(binder) => views.behavior_rows.id(project, &(binder.path.clone(), file.name.clone())),
        None => file.uid,
    };
    let indexed = |IndexProgress { done, total, .. }| Indexed { done, total };
    let hidden = |category: Category| {
        open.map_or(0, |binder| binder.files(category).filter(|file| !is_havok_file(&file.name)).count())
    };
    Ok(ViewInfo {
        category: state.category,
        binder,
        file: state.file.and_then(entry).map(|file| FileInfo {
            file: file.uid,
            row: row(file),
            name: bare_name(&file.name).to_owned(),
            path: file.name.to_string(),
            doc: open.and_then(|binder| binder.doc(file.uid)),
            is_behavior: state.category == Some(Category::Behavior) && is_behavior_graph(&file.name),
        }),
        compressed: picked.iter().filter(|file| entry(**file).is_some_and(|file| file.is_compressed())).count(),
        picked,
        hidden: state.category.map_or(0, hidden),
        error: state.error.clone(),
        asked: state.asked.clone(),
        can_paste: views.clipboard.is_some(),
        jumps: state.jumps,
        needs_statuses: !without_statuses(project, view)?.is_empty(),
        compressions: compressions(model.descriptor.project_type),
        index: (view.editor == BEHAVIOR).then(|| BehaviorFiles::progress(project).map(indexed)).transpose()?,
    })
}
