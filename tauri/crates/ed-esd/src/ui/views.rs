//! What each view shows and has selected (`EsdSelection.cs`, `EsdViewHandler.cs`).

use std::collections::{HashMap, HashSet};

use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::{AppError, DocId, Event, Part, Project, Registry, Result, TaskContext};
use sb_core::filter::Filter;
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::place::{locate, Place};
use super::{words, OfView, EDITOR};
use crate::esd_core::bank::{history, open, Container, Contents, EsdBank, EsdFile};
use crate::esd_core::layout::sub_machine;
use crate::esd_core::{Block, EsdModel, Machine, ScriptKind};

pub(super) fn register(r: &mut Registry) {
    r.query("esd/views", |project, (): ()| {
        let views = project.parts.get::<EsdViews>()?;
        Ok(OpenViews { views: views.open_views().map(|(view, _)| view).collect(), active: views.active() })
    });
    r.query("esd/view", panel);
    r.edit("esd/view/open", |project, (): ()| EsdViews::open(project));
    r.edit("esd/view/close", |project, args: OfView| EsdViews::close(project, args.view));
    r.edit("esd/view/activate", |project, args: OfView| EsdViews::activate(project, args.view));
    r.edit("esd/view/search", |project, args: SearchInView| {
        EsdViews::change(project, args.view, ViewChange::Filter, |view| {
            view.searches.insert(args.list, args.search);
        })
    });
    r.edit("esd/view/select", |project, args: SelectBlock| EsdViews::select(project, args.view, args.block));
    r.edit("esd/view/go-state", |project, args: GoState| {
        EsdViews::go_to_state(project, args.view, parse_id(&args.state)?)
    });
    r.edit("esd/view/go-machine", |project, args: GoMachine| {
        EsdViews::go_to_machine(project, args.view, parse_id(&args.machine)?)
    });
    r.edit("esd/view/back", |project, args: OfView| EsdViews::back(project, args.view));
    r.edit("esd/view/unfold", |project, args: Unfold| EsdViews::unfold(project, args));
    r.task("esd/view/open-container", |cx: TaskContext, args: OfView| open_container(&cx, args.view));
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "OpenEsdViews")]
pub struct OpenViews {
    pub views: Vec<u32>,
    pub active: u32,
}

/// The views of the editor. There is always one. A closed one leaves its place empty for the next, so that the numbers of the
/// others stay.
#[derive(Debug)]
pub struct EsdViews {
    views: Vec<Option<EsdView>>,
    active: u32,
}

impl Part for EsdViews {}

impl Default for EsdViews {
    fn default() -> Self {
        Self { views: vec![Some(EsdView::default())], active: 0 }
    }
}

/// What is gone meanwhile doesn't count: then the view shows what it would when it came anew.
#[derive(Debug, Clone, Default)]
pub struct EsdView {
    container: Option<DocId>,
    file: Option<u32>,
    machine: Option<i64>,
    block: Option<BlockAt>,
    /// Where transitions and calls were followed from.
    back: Vec<Visited>,
    searches: HashMap<Searched, Search>,
    /// The binders whose ESDs are listed.
    pub(super) unfolded: HashSet<DocId>,
    pub(super) folded_kinds: HashSet<ScriptKind>,
    /// What to show once the container is read.
    link: Option<Link>,
}

/// `<ESD>[/<machine ID>]`
#[derive(Debug, Clone)]
struct Link {
    file: String,
    machine: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Visited {
    file: u32,
    machine: i64,
    block: Option<BlockAt>,
}

/// A block where a state leads to it. A condition can be in several.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "EsdBlockAt")]
pub struct BlockAt {
    /// The id of a state, command or condition.
    pub block: u32,
    /// The ID of the state in the game, as text because it has 64 bits.
    #[serde(with = "as_text")]
    #[ts(type = "string")]
    pub state: i64,
}

/// An ID of the game as text.
pub(crate) mod as_text {
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(id: &i64, to: S) -> Result<S::Ok, S::Error> {
        to.collect_str(id)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<i64, D::Error> {
        String::deserialize(from)?.parse().map_err(D::Error::custom)
    }
}

pub(super) fn parse_id(id: &str) -> Result<i64> {
    id.trim().parse().map_err(|_| AppError::invalid(format!("\"{id}\" is no ID")))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, TS)]
#[ts(rename = "EsdSearched")]
pub enum Searched {
    Files,
    Machines,
    States,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "EsdSearch")]
pub struct Search {
    pub text: String,
    /// A term has to be the whole text.
    pub exact: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SearchInEsdView")]
pub struct SearchInView {
    pub view: u32,
    pub list: Searched,
    pub search: Search,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SelectEsdBlock")]
pub struct SelectBlock {
    pub view: u32,
    /// Null for none: the properties are those of the machine.
    pub block: Option<BlockAt>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "GoToEsdState")]
pub struct GoState {
    pub view: u32,
    /// The ID in the game.
    pub state: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "GoToEsdMachine")]
pub struct GoMachine {
    pub view: u32,
    /// The ID in the game.
    pub machine: String,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "UnfoldEsdFiles")]
pub struct Unfold {
    pub view: u32,
    /// A row of `esd/view-files`: a binder or the heading of a kind.
    pub row: u32,
    pub open: bool,
}

/// What a view shows. There are no `docs`: it changes with the view as well as with the files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EsdViewPanel")]
pub struct ViewPanel {
    pub version: u32,
    pub container: Option<ShownContainer>,
    pub file: Option<ShownFile>,
    /// The ID in the game.
    pub machine: Option<String>,
    pub block: Option<BlockAt>,
    pub file_search: Search,
    pub machine_search: Search,
    pub state_search: Search,
    pub can_go_back: bool,
    /// Demon's Souls has no calls, no results and no commands that run while a state waits.
    pub is_des: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ShownEsdContainer")]
pub struct ShownContainer {
    pub container: DocId,
    pub name: String,
    pub is_binder: bool,
    /// Whether its files are here. If not, `esd/view/open-container` reads them.
    pub read: bool,
    /// Why it couldn't be read.
    pub problem: Option<String>,
    pub alias: String,
    pub delete_refusal: Option<String>,
    /// What deleting it does.
    pub delete_tip: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ShownEsdFile")]
pub struct ShownFile {
    pub file: u32,
    pub name: String,
    /// Why it couldn't be read.
    pub problem: Option<String>,
    pub alias: String,
    pub delete_refusal: Option<String>,
}

fn panel(project: &Project, args: OfView) -> Result<ViewPanel> {
    let view = EsdViews::of(project, args.view)?;
    let (bank, words) = (project.parts.get::<EsdBank>()?, words(project));
    let aliases = &project.parts.get::<ProjectModel>()?.aliases;
    let text = |key: Option<&str>| key.map(|key| words.get(key).to_owned());
    let file = view.file(project)?;
    let shown = view.shown(project)?;
    let container = view.container(project)?.map(|container| ShownContainer {
        container: container.doc,
        name: container.name.clone(),
        is_binder: container.is_binder,
        read: container.is_read(),
        problem: match &container.contents {
            Contents::Failed(error) => Some(error.message.clone()),
            _ => None,
        },
        alias: container.alias(aliases).unwrap_or_default().to_owned(),
        delete_refusal: text(bank.delete_container_refusal(container.doc)),
        delete_tip: words.get(delete_tip(container)).to_owned(),
    });
    Ok(ViewPanel {
        version: project.version(),
        container,
        file: file.map(|file| ShownFile {
            file: file.id,
            name: file.name.clone(),
            problem: file.content.as_ref().err().map(|error| error.message.clone()),
            alias: file.alias(aliases).unwrap_or_default().to_owned(),
            delete_refusal: text(bank.delete_refusal(file.id)),
        }),
        machine: shown.as_ref().map(|shown| shown.machine.to_string()),
        block: shown.as_ref().and_then(|shown| Some(shown.selected()?.at())),
        file_search: view.search(Searched::Files),
        machine_search: view.search(Searched::Machines),
        state_search: view.search(Searched::States),
        can_go_back: view.back.iter().any(|visited| visited.exists(project)),
        is_des: file.is_some_and(|file| file.is_dlse),
    })
}

fn delete_tip(container: &Container) -> &'static str {
    match () {
        () if container.is_new() => "ESD_File_Delete_New_TT",
        () if container.in_game => "ESD_File_Delete_Revert_TT",
        () => "ESD_File_Delete_Project_TT",
    }
}

/// The machine that a view shows.
#[derive(Clone, Copy)]
pub struct Shown<'a> {
    pub file: &'a EsdFile,
    pub model: &'a EsdModel,
    pub machine: i64,
    pub states: &'a Machine,
    block: Option<BlockAt>,
}

impl Shown<'_> {
    pub fn selected(&self) -> Option<Place> {
        self.locate(self.block?)
    }

    pub fn locate(&self, at: BlockAt) -> Option<Place> {
        locate(self.model, self.states, at)
    }
}

impl Visited {
    fn exists(&self, project: &Project) -> bool {
        let bank = project.parts.get::<EsdBank>();
        bank.is_ok_and(|bank| is_listed(bank, self.file).is_some_and(|model| model.machine(self.machine).is_some()))
    }
}

/// The ESD, unless it was deleted or couldn't be read.
fn is_listed(bank: &EsdBank, file: u32) -> Option<&EsdModel> {
    let file = bank.file(file)?;
    bank.container(file.container).ok().filter(|container| container.files().contains(&file.id))?;
    file.model()
}

impl EsdView {
    pub fn container<'a>(&self, project: &'a Project) -> Result<Option<&'a Container>> {
        let bank = project.parts.get::<EsdBank>()?;
        Ok(self.container.and_then(|container| bank.container(container).ok()))
    }

    /// Of a container with a single ESD always that one.
    pub fn file<'a>(&self, project: &'a Project) -> Result<Option<&'a EsdFile>> {
        let bank = project.parts.get::<EsdBank>()?;
        let Some(container) = self.container(project)? else { return Ok(None) };
        let chosen = self.file.filter(|file| container.files().contains(file));
        let only = || match container.files() {
            [only] => Some(*only),
            _ => None,
        };
        Ok(chosen.or_else(only).and_then(|file| bank.file(file)))
    }

    /// `None` without a file that could be read.
    pub fn shown<'a>(&self, project: &'a Project) -> Result<Option<Shown<'a>>> {
        let Some(file) = self.file(project)? else { return Ok(None) };
        let Some(model) = file.model() else { return Ok(None) };
        let chosen = self.machine.filter(|_| self.file == Some(file.id));
        let shown = |machine| Some(Shown { file, model, machine, states: model.machine(machine)?, block: None });
        let found = chosen.and_then(shown).map(|shown| Shown { block: self.block, ..shown });
        Ok(found.or_else(|| shown(first_machine(model)?)))
    }

    pub fn search(&self, what: Searched) -> Search {
        self.searches.get(&what).cloned().unwrap_or_default()
    }

    pub(super) fn filter(&self, what: Searched) -> Filter {
        self.searches.get(&what).map(|search| Filter::parse(&search.text, search.exact)).unwrap_or_default()
    }

    /// Sets the file and forgets all that belongs to the one before.
    fn show_file(&mut self, container: DocId, file: Option<u32>) {
        if (self.container, self.file) != (Some(container), file) {
            (self.container, self.file, self.machine, self.block) = (Some(container), file, None, None);
            self.back.clear();
        }
        self.link = None;
    }
}

/// The one with the lowest ID that the game starts, or else the first sub-machine by ID.
fn first_machine(model: &EsdModel) -> Option<i64> {
    model.machines().keys().copied().min_by_key(|id| (sub_machine(*id).is_some(), *id))
}

impl EsdViews {
    /// `NotFound` when it is closed.
    pub fn get(&self, view: u32) -> Result<&EsdView> {
        self.views.get(view as usize).and_then(Option::as_ref).ok_or_else(closed)
    }

    pub fn of(project: &Project, view: u32) -> Result<&EsdView> {
        project.parts.get::<Self>()?.get(view)
    }

    pub fn open_views(&self) -> impl Iterator<Item = (u32, &EsdView)> {
        (0..).zip(&self.views).filter_map(|(number, view)| Some((number, view.as_ref()?)))
    }

    /// The one that links use.
    pub fn active(&self) -> u32 {
        self.active
    }

    /// The new view is the active one.
    pub fn open(project: &mut Project) -> Result<u32> {
        let views = project.parts.get_mut::<Self>()?;
        let free = views.views.iter().position(Option::is_none).unwrap_or(views.views.len());
        if free == views.views.len() {
            views.views.push(None);
        }
        views.views[free] = Some(EsdView::default());
        views.active = free as u32;
        emit(project, free as u32, ViewChange::Opened);
        Ok(free as u32)
    }

    /// The last one can't be closed. Its steps go with it.
    pub fn close(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        if views.open_views().count() < 2 {
            return Err(AppError::refused(words(project).get("ESD_View_Last")));
        }
        views.views[view as usize] = None;
        if views.active == view {
            views.active = views.open_views().last().map_or(0, |(number, _)| number);
        }
        crate::tools::forget(project, view);
        crate::merge::forget(project, view);
        project.forget(history(view))?;
        emit(project, view, ViewChange::Closed);
        Ok(())
    }

    pub fn activate(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        views.active = view;
        Ok(())
    }

    pub(super) fn change(
        project: &mut Project,
        view: u32,
        what: ViewChange,
        change: impl FnOnce(&mut EsdView),
    ) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        change(views.views.get_mut(view as usize).and_then(Option::as_mut).ok_or_else(closed)?);
        emit(project, view, what);
        Ok(())
    }

    /// Shows a container, and its ESD when it has only one. One that isn't read is empty until [`open_container`] ran.
    pub fn select_container(project: &mut Project, view: u32, container: DocId) -> Result<()> {
        let bank = project.parts.get::<EsdBank>()?;
        let only = match bank.container(container)?.files() {
            [only] => Some(*only),
            _ => None,
        };
        if Self::of(project, view)?.container == Some(container) {
            return Ok(());
        }
        Self::change(project, view, ViewChange::Active, |view| view.show_file(container, only))
    }

    pub fn select_file(project: &mut Project, view: u32, file: u32) -> Result<()> {
        let bank = project.parts.get::<EsdBank>()?;
        let container = bank.file(file).ok_or_else(|| gone("ESD"))?.container;
        Self::change(project, view, ViewChange::Active, |view| {
            view.show_file(container, Some(file));
            view.unfolded.insert(container);
        })
    }

    pub fn select_machine(project: &mut Project, view: u32, machine: i64) -> Result<()> {
        let Some(shown) = Self::of(project, view)?.shown(project)? else { return Ok(()) };
        let file = shown.file.id;
        if shown.machine == machine || shown.model.machine(machine).is_none() {
            return Ok(());
        }
        Self::change(project, view, ViewChange::Active, |view| {
            (view.file, view.machine, view.block) = (Some(file), Some(machine), None);
        })
    }

    /// Selects a block of the machine that the view shows.
    pub fn select(project: &mut Project, view: u32, block: Option<BlockAt>) -> Result<()> {
        let Some(shown) = Self::of(project, view)?.shown(project)? else { return Ok(()) };
        let (file, machine) = (shown.file.id, shown.machine);
        let block = block.and_then(|at| shown.locate(at)).map(|place| place.at());
        Self::change(project, view, ViewChange::Selection, |view| {
            (view.file, view.machine, view.block) = (Some(file), Some(machine), block);
        })
    }

    /// Goes to a state of the machine, and remembers where the view was.
    pub fn go_to_state(project: &mut Project, view: u32, state: i64) -> Result<()> {
        let shown = Self::of(project, view)?.shown(project)?;
        let Some((shown, id)) = shown.and_then(|shown| Some((shown, *shown.states.get(&state)?))) else {
            return Err(AppError::not_found(words(project).get("ESD_Edit_No_State")));
        };
        let (file, machine) = (shown.file.id, shown.machine);
        let block = BlockAt { block: Block::State(id).uid(), state };
        Self::go(project, view, file, machine, Some(block))
    }

    /// Goes to another machine of the file, and remembers where the view was.
    pub fn go_to_machine(project: &mut Project, view: u32, machine: i64) -> Result<()> {
        let shown = Self::of(project, view)?.shown(project)?;
        let Some(shown) = shown.filter(|shown| shown.model.machine(machine).is_some()) else {
            return Err(AppError::not_found(words(project).get("ESD_Edit_No_Machine")));
        };
        let file = shown.file.id;
        Self::go(project, view, file, machine, None)
    }

    /// Shows a block of any ESD, and remembers where the view was when it is one of the same file.
    pub(crate) fn go(project: &mut Project, view: u32, file: u32, machine: i64, block: Option<BlockAt>) -> Result<()> {
        let shown = Self::of(project, view)?.shown(project)?;
        let from = shown.map(|shown| Visited {
            file: shown.file.id,
            machine: shown.machine,
            block: shown.selected().map(|place| place.at()),
        });
        let to = Visited { file, machine, block };
        Self::show_place(project, view, to)?;
        Self::change(project, view, ViewChange::Selection, |view| {
            view.back.extend(from.filter(|from| from.file == file && *from != to));
        })
    }

    fn show_place(project: &mut Project, view: u32, to: Visited) -> Result<()> {
        let bank = project.parts.get::<EsdBank>()?;
        let container = bank.file(to.file).ok_or_else(|| gone("ESD"))?.container;
        Self::change(project, view, ViewChange::Active, |view| {
            view.show_file(container, Some(to.file));
            (view.machine, view.block) = (Some(to.machine), to.block);
            view.unfolded.insert(container);
        })
    }

    /// Where the last transition or call was followed from. Machines that were deleted since are passed over.
    pub fn back(project: &mut Project, view: u32) -> Result<()> {
        let mut back = Self::of(project, view)?.back.clone();
        let to = std::iter::from_fn(|| back.pop()).find(|to| to.exists(project));
        if let Some(to) = to {
            Self::show_place(project, view, to)?;
        }
        Self::change(project, view, ViewChange::Selection, |view| view.back = back)
    }

    /// Shows the first of these objects that is in a machine now, or else the first that is an ESD.
    pub(crate) fn show(project: &mut Project, view: u32, objects: &[u32]) -> Result<()> {
        let bank = project.parts.get::<EsdBank>()?;
        let view_of = Self::of(project, view)?;
        let near = view_of.shown(project)?.map(|shown| (shown.file.id, shown.machine));
        let of_block = |uid: &u32| {
            let (file, _) = bank.find_block(*uid)?;
            let model = is_listed(bank, file.id)?;
            // The machine that is shown comes first
            let shown = near.filter(|(shown, _)| *shown == file.id).map(|(_, machine)| machine);
            let machines = shown.into_iter().chain(model.machines().keys().copied());
            let mut found = machines.filter_map(|id| Some((id, find_block(model, model.machine(id)?, *uid)?)));
            found.next().map(|(machine, block)| Visited { file: file.id, machine, block: Some(block) })
        };
        if let Some(to) = objects.iter().find_map(of_block) {
            return Self::show_place(project, view, to);
        }
        let file = objects.iter().copied().find(|file| is_listed(bank, *file).is_some());
        file.map_or(Ok(()), |file| Self::select_file(project, view, file))
    }

    fn unfold(project: &mut Project, args: Unfold) -> Result<()> {
        let kind = super::lists::kind_of_row(args.row);
        Self::change(project, args.view, ViewChange::Filter, |view| match (kind, args.open) {
            (Some(kind), true) => drop(view.folded_kinds.remove(&kind)),
            (Some(kind), false) => drop(view.folded_kinds.insert(kind)),
            (None, true) => drop(view.unfolded.insert(DocId(args.row))),
            (None, false) => drop(view.unfolded.remove(&DocId(args.row))),
        })
    }

    /// Follows `search/<value>`, or `select/<container>[/<ESD>[/<machine ID>]]`, in the active view. When the container
    /// isn't read, the view shows it and [`open_container`] goes on.
    pub(crate) fn navigate(project: &mut Project, command: &[&str]) -> Result<()> {
        let view = project.parts.get::<Self>()?.active();
        if let ["search", value, ..] = command {
            crate::tools::ask(project, value)?;
            return Self::change(project, view, ViewChange::Filter, |_| {});
        }
        let ["select", name, rest @ ..] = command else {
            return Err(AppError::unsupported(format!("There is no \"{EDITOR}/{}\"", command.join("/"))));
        };
        let bank = project.parts.get::<EsdBank>()?;
        let no_file = || AppError::not_found(words(project).format("ESD_Data_Log_Failed_to_Find_File", &[name]));
        let container = bank.find(name).ok_or_else(no_file)?;
        let (doc, is_waiting) = (container.doc, matches!(container.contents, Contents::NotRead));
        let link = rest
            .first()
            .filter(|file| !file.is_empty())
            .map(|file| Link { file: (*file).to_owned(), machine: rest.get(1).and_then(|id| id.trim().parse().ok()) });
        Self::select_container(project, view, doc)?;
        Self::change(project, view, ViewChange::Filter, |view| {
            view.unfolded.insert(doc);
        })?;
        match link {
            Some(link) if is_waiting => Self::change(project, view, ViewChange::Active, |view| view.link = Some(link)),
            Some(link) => Self::follow(project, view, doc, &link),
            None => Ok(()),
        }
    }

    pub(crate) fn show_script(
        project: &mut Project,
        view: u32,
        doc: DocId,
        name: Option<&str>,
        machine: Option<i64>,
    ) -> Result<()> {
        let waiting = matches!(project.parts.get::<EsdBank>()?.container(doc)?.contents, Contents::NotRead);
        Self::select_container(project, view, doc)?;
        Self::change(project, view, ViewChange::Filter, |view| {
            view.unfolded.insert(doc);
        })?;
        let Some(name) = name else { return Ok(()) };
        let link = Link { file: name.to_owned(), machine };
        if waiting {
            Self::change(project, view, ViewChange::Active, |view| view.link = Some(link))
        } else {
            Self::follow(project, view, doc, &link)
        }
    }

    fn follow(project: &mut Project, view: u32, container: DocId, link: &Link) -> Result<()> {
        let bank = project.parts.get::<EsdBank>()?;
        let container = bank.container(container)?;
        let file = bank.files_of(container).find(|file| file.name.eq_ignore_ascii_case(&link.file));
        let Some(file) = file else {
            return Err(AppError::not_found(words(project).format("ESD_Reference_Missing", &[&link.file])));
        };
        let machine = link.machine.filter(|id| file.model().is_some_and(|model| model.machine(*id).is_some()));
        let file = file.id;
        Self::select_file(project, view, file)?;
        machine.map_or(Ok(()), |machine| Self::select_machine(project, view, machine))
    }
}

/// Where a machine has a block, first by the ID of the state.
pub(crate) fn find_block(model: &EsdModel, machine: &Machine, block: u32) -> Option<BlockAt> {
    let state = *machine.keys().min()?;
    locate(model, machine, BlockAt { block, state }).map(|place| place.at())
}

/// Reads the container that a view shows, unless it is read, and follows a link that waited for it. The view may show
/// another one meanwhile.
fn open_container(cx: &TaskContext, view: u32) -> Result<()> {
    let Some(container) = cx.read(|project| Ok(EsdViews::of(project, view)?.container))? else { return Ok(()) };
    let read = open(cx, container);
    cx.edit(|project| {
        let Ok(shown) = EsdViews::of(project, view) else { return Ok(()) };
        if shown.container != Some(container) {
            return Ok(());
        }
        let link = shown.link.clone().filter(|_| read.is_ok());
        // Also when it couldn't be read: the page asks for the reason
        EsdViews::change(project, view, ViewChange::Active, |view| view.link = None)?;
        link.map_or(Ok(()), |link| EsdViews::follow(project, view, container, &link))
    })?;
    read
}

fn closed() -> AppError {
    AppError::not_found("The view is closed")
}

fn gone(what: &str) -> AppError {
    AppError::not_found(format!("The {what} isn't there any more"))
}

fn emit(project: &Project, view: u32, change: ViewChange) {
    let editor = EDITOR.to_owned();
    project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor, view, change }));
}
