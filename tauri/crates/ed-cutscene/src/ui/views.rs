//! What each view shows and has selected (`CutsceneViewHandler.cs`, `CutsceneEditorView.cs`), what the views share, and the links
//! of `CutsceneEditorScreen.cs`.

use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::{AppError, Changes, DocId, Event, Part, Project, Registry, Result, TaskContext};
use sb_core::filter::Filter;
use sb_edit::Edit;
use sb_maps::read::map_names;
use sb_project::project_model::ProjectModel;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::scene::Scenes;
use super::{no_cut, words, EDITOR};
use crate::core::bank::{self, history, Contents, Cutscene, CutsceneBank, Index};
use crate::core::cuts::CutClip;
use crate::core::resource_types::{ANIMATION, OFFSET};
use crate::core::{Content, Cut};

pub(super) fn register(r: &mut Registry) {
    r.edit("cutscene/view/open", |project, (): ()| CutsceneViews::open(project));
    r.edit("cutscene/view/close", |project, args: OfView| CutsceneViews::close(project, args.view));
    r.edit("cutscene/view/activate", |project, args: OfView| CutsceneViews::activate(project, args.view));
    r.edit("cutscene/view/search", |project, args: SearchInView| {
        CutsceneViews::change(project, args.view, ViewChange::Filter, |view| match args.what {
            Searched::Cutscenes => view.search = args.search,
            Searched::Properties => view.property_search = args.search,
        })
    });
    r.edit("cutscene/view/select-cut", |project, args: SelectCut| {
        CutsceneViews::select_cut(project, args.view, args.cut)
    });
    r.edit("cutscene/view/select-event", |project, args: SelectEvent| {
        CutsceneViews::select_event(project, args.view, args.event)
    });
    r.edit("cutscene/view/select-placement", |project, args: SelectPlacement| {
        CutsceneViews::change(project, args.view, ViewChange::Selection, |view| {
            view.placement = args.animation;
            if args.animation.is_some() {
                view.event = None;
                view.key = None;
            }
        })
    });
    r.edit("cutscene/view/select-key", |project, args: SelectKey| {
        CutsceneViews::change(project, args.view, ViewChange::Selection, |view| view.key = args.frame)
    });
    r.edit("cutscene/view/deselect", |project, args: Deselect| {
        if args.step && super::viewport::cancel_pick(project, args.view) {
            emit(project, args.view, ViewChange::Active);
            return Ok(());
        }
        CutsceneViews::change(project, args.view, ViewChange::Selection, |view| match view.key {
            Some(_) if args.step => view.key = None,
            _ => view.deselect(),
        })
    });
    r.edit("cutscene/view/map", choose_map);
    r.task("cutscene/view/read", |cx, args: OfView| read(&cx, args.view));
    r.task("cutscene/templates/read", |cx, (): ()| read_index(&cx));
    r.query("cutscene/views", |project, (): ()| {
        let views = project.parts.get::<CutsceneViews>()?;
        let open = views.open_views().map(|(view, _)| view).collect();
        Ok(OpenCutsceneViews { views: open, active: views.active() })
    });
    r.query("cutscene/view", panel);
    r.query("cutscene/maps", |project, (): ()| all_maps(project));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfCutsceneView")]
pub struct OfView {
    pub view: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "SearchedCutscenes")]
pub enum Searched {
    Cutscenes,
    Properties,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "CutsceneSearch")]
pub struct Search {
    pub text: String,
    /// A term has to be the whole text.
    pub exact: bool,
}

impl Search {
    pub(super) fn filter(&self) -> Filter {
        Filter::parse(&self.text, self.exact)
    }
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SearchInCutsceneView")]
pub struct SearchInView {
    pub view: u32,
    pub what: Searched,
    pub search: Search,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SelectCutsceneCut")]
pub struct SelectCut {
    pub view: u32,
    pub cut: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SelectCutsceneEvent")]
pub struct SelectEvent {
    pub view: u32,
    pub event: Option<u32>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SelectCutscenePlacement")]
pub struct SelectPlacement {
    pub view: u32,
    /// The resource of the animation that is placed.
    pub animation: Option<u32>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SelectCutsceneKey")]
pub struct SelectKey {
    pub view: u32,
    /// Of a key of the camera whose event is selected.
    pub frame: Option<i32>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "DeselectInCutscene")]
pub struct Deselect {
    pub view: u32,
    /// Only the camera key if one is selected.
    pub step: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ChooseCutsceneMap")]
pub struct ChooseMap {
    pub view: u32,
    pub map: Option<String>,
}

/// The views of the editor and what they share. There is always one. A closed one leaves its place empty for the next, so that
/// the numbers of the others stay.
#[derive(Debug)]
pub struct CutsceneViews {
    views: Vec<Option<CutsceneView>>,
    active: u32,
    /// The map chosen for each cutscene by its name, over the one that this implies.
    maps: HashMap<String, Option<String>>,
    pub(super) copied_file: Option<DocId>,
    pub(super) copied_cut: Option<Arc<CutClip>>,
    /// What new events and starters are made from. `None` until it is asked for.
    index: Option<Arc<Index>>,
    pub(super) scenes: Scenes,
    pub(super) gparams: super::gparam::GparamCache,
    pub(super) character: Option<super::new_actor::ReadCharacter>,
}

impl Part for CutsceneViews {}

impl Default for CutsceneViews {
    fn default() -> Self {
        Self {
            views: vec![Some(CutsceneView::default())],
            active: 0,
            maps: HashMap::new(),
            copied_file: None,
            copied_cut: None,
            index: None,
            scenes: Scenes::default(),
            gparams: Default::default(),
            character: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CutsceneView {
    cutscene: Option<DocId>,
    /// The id of a cut and its place in the cutscene. When it is gone the one at its place is shown.
    cut: Option<(u32, usize)>,
    event: Option<u32>,
    /// The timeline of the event that was selected last. New events go under it.
    timeline: Option<u32>,
    /// The resource of an animation.
    placement: Option<u32>,
    /// The frame of a key of the selected camera.
    key: Option<i32>,
    pub(super) search: Search,
    pub(super) property_search: Search,
    /// The cut that a link asked for, until the cutscene is read.
    wanted: Option<usize>,
}

/// A cut that a view shows, with what it is in.
#[derive(Clone, Copy)]
pub(super) struct Shown<'a> {
    pub view: &'a CutsceneView,
    pub cutscene: &'a Cutscene,
    pub content: &'a Arc<Content>,
    pub cut: &'a Arc<Cut>,
    pub place: usize,
}

impl<'a> Shown<'a> {
    pub fn event(&self) -> Option<&'a Arc<crate::core::Event>> {
        self.cut.event(self.view.event?)
    }

    /// The timeline that new events go under.
    pub fn timeline(&self) -> Option<u32> {
        self.view.timeline.filter(|timeline| self.cut.timeline(*timeline).is_some())
    }

    /// The animation whose placement is shown in place of an event.
    pub fn placement(&self) -> Option<u32> {
        let is_there = |id: &u32| self.cut.events().any(|event| event.resource.id() == Some(*id));
        self.view.placement.filter(is_there)
    }

    pub fn key(&self) -> Option<i32> {
        self.view.key
    }
}

impl CutsceneView {
    pub fn cutscene<'a>(&self, bank: &'a CutsceneBank) -> Option<&'a Cutscene> {
        bank.cutscene(self.cutscene?).ok()
    }

    /// `None` when no cutscene is selected, or its file isn't read.
    pub(super) fn shown<'a>(&'a self, bank: &'a CutsceneBank) -> Option<Shown<'a>> {
        let cutscene = self.cutscene(bank)?;
        let content = cutscene.content()?;
        let place = match self.cut {
            Some((id, place)) => {
                let now = content.cuts.iter().position(|cut| cut.id == id);
                now.unwrap_or_else(|| place.min(content.cuts.len().saturating_sub(1)))
            }
            None => 0,
        };
        let cut = content.cuts.get(place)?;
        Some(Shown { view: self, cutscene, content, cut, place })
    }

    pub(super) fn select_key(&mut self, frame: Option<i32>) {
        self.key = frame;
    }

    fn deselect(&mut self) {
        (self.event, self.timeline, self.placement, self.key) = (None, None, None, None);
    }
}

impl CutsceneViews {
    /// `NotFound` when it is closed.
    pub fn get(&self, view: u32) -> Result<&CutsceneView> {
        self.views.get(view as usize).and_then(Option::as_ref).ok_or_else(closed)
    }

    pub fn open_views(&self) -> impl Iterator<Item = (u32, &CutsceneView)> {
        (0..).zip(&self.views).filter_map(|(number, view)| Some((number, view.as_ref()?)))
    }

    /// The one that links use.
    pub fn active(&self) -> u32 {
        self.active
    }

    pub(super) fn index(&self) -> Option<&Arc<Index>> {
        self.index.as_ref()
    }

    /// The map behind a cutscene: the chosen one, or the one of its name if the project has that.
    pub(super) fn map_of(&self, project: &Project, cutscene: &Cutscene) -> Option<String> {
        if let Some(chosen) = self.maps.get(&cutscene.name.to_ascii_lowercase()) {
            return chosen.clone();
        }
        let implied = implied_map(&cutscene.name)?;
        let model = project.parts.get::<ProjectModel>().ok()?;
        map_names(model).into_iter().find(|map| map.eq_ignore_ascii_case(&implied)).map(str::to_owned)
    }

    /// The new view is the active one.
    fn open(project: &mut Project) -> Result<u32> {
        let views = project.parts.get_mut::<Self>()?;
        let free = views.views.iter().position(Option::is_none).unwrap_or(views.views.len());
        if free == views.views.len() {
            views.views.push(None);
        }
        views.views[free] = Some(CutsceneView::default());
        views.active = free as u32;
        emit(project, free as u32, ViewChange::Opened);
        Ok(free as u32)
    }

    /// The last one can't be closed. Its steps go with it.
    fn close(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        if views.open_views().count() < 2 {
            return Err(AppError::refused("The last view stays open"));
        }
        views.views[view as usize] = None;
        if views.active == view {
            views.active = views.open_views().last().map_or(0, |(number, _)| number);
        }
        project.forget(history(view))?;
        super::viewport::closed(project, view);
        emit(project, view, ViewChange::Closed);
        Ok(())
    }

    fn activate(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        views.active = view;
        Ok(())
    }

    pub(super) fn change(
        project: &mut Project,
        view: u32,
        what: ViewChange,
        change: impl FnOnce(&mut CutsceneView),
    ) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        change(views.views.get_mut(view as usize).and_then(Option::as_mut).ok_or_else(closed)?);
        emit(project, view, what);
        Ok(())
    }

    /// Follows a link to a cut of an open file. Keep the current selection when already
    /// there unless the caller specified an event. The event uses the editor's stable id.
    pub fn show(project: &mut Project, view: u32, doc: DocId, cut: usize, event: Option<u32>) -> Result<()> {
        let bank = project.parts.get::<CutsceneBank>()?;
        let wanted = bank.content(doc)?.cuts.get(cut).ok_or_else(no_cut)?;
        if event.is_some_and(|id| wanted.event(id).is_none()) {
            return Err(AppError::not_found("The event is no longer in this cut"));
        }
        let same = project
            .parts
            .get::<Self>()?
            .get(view)?
            .shown(bank)
            .is_some_and(|shown| shown.cutscene.doc == doc && shown.place == cut);
        if !same {
            Self::select_cutscene(project, view, doc, Some(cut))?;
        }
        if event.is_some() {
            Self::select_event(project, view, event)?;
        }
        Ok(())
    }

    /// Shows a cutscene from its first cut on. `cutscene/view/read` reads it if that wasn't done yet.
    pub(super) fn select_cutscene(project: &mut Project, view: u32, doc: DocId, cut: Option<usize>) -> Result<()> {
        project.parts.get::<CutsceneBank>()?.cutscene(doc)?;
        if cut.is_none() && project.parts.get::<Self>()?.get(view)?.cutscene == Some(doc) {
            return Ok(());
        }
        Self::change(project, view, ViewChange::Active, |view| {
            view.deselect();
            (view.cutscene, view.cut, view.wanted) = (Some(doc), None, cut);
        })?;
        Self::find_wanted(project, view)
    }

    pub(super) fn select_cut(project: &mut Project, view: u32, cut: u32) -> Result<()> {
        let bank = project.parts.get::<CutsceneBank>()?;
        let shown = project.parts.get::<Self>()?.get(view)?.shown(bank).ok_or_else(no_cut)?;
        let place = shown.content.cuts.iter().position(|other| other.id == cut).ok_or_else(no_cut)?;
        if shown.place == place && shown.view.cut.is_some() {
            return Ok(());
        }
        Self::change(project, view, ViewChange::Active, |view| {
            view.deselect();
            view.cut = Some((cut, place));
        })
    }

    /// An event of an `offset.sib` or an animation also selects the placement it is of.
    pub(super) fn select_event(project: &mut Project, view: u32, event: Option<u32>) -> Result<()> {
        let bank = project.parts.get::<CutsceneBank>()?;
        let shown = project.parts.get::<Self>()?.get(view)?.shown(bank).ok_or_else(no_cut)?;
        let selected = event.and_then(|event| shown.cut.event(event));
        let resource = selected.and_then(|event| shown.content.resource_of(event));
        let timeline = event.and_then(|event| shown.cut.timeline_of(event)).map(|timeline| timeline.id);
        let placement = resource.and_then(|resource| match resource.kind() {
            ANIMATION => Some(resource.id),
            OFFSET => {
                let placements = crate::core::placement::placements(shown.content, shown.cut);
                placements.iter().find(|placement| placement.offset == event).map(|placement| placement.animation)
            }
            _ => None,
        });
        let same_resource = shown.event().map(|event| event.resource) == selected.map(|event| event.resource);
        let event = selected.map(|event| event.id);
        Self::change(project, view, ViewChange::Selection, |view| {
            (view.event, view.timeline, view.placement) = (event, timeline, placement);
            if !same_resource {
                view.key = None;
            }
        })
    }

    /// Follows `select/<name>[/<cut>]` in the active view.
    pub(crate) fn navigate(project: &mut Project, command: &[&str]) -> Result<()> {
        let (name, cut) = match command {
            ["select", name] => (name, None),
            ["select", name, cut, ..] => (name, cut.trim().parse().ok()),
            _ => return Err(AppError::unsupported(format!("There is no \"{EDITOR}/{}\"", command.join("/")))),
        };
        let view = project.parts.get::<Self>()?.active();
        let cutscene = project.parts.get::<CutsceneBank>()?.find(name).map(|cutscene| cutscene.doc);
        let missing = || AppError::not_found(format!("The project has no cutscene {name}."));
        Self::select_cutscene(project, view, cutscene.ok_or_else(missing)?, Some(cut.unwrap_or(0)))
    }

    /// Selects the cut of a link once the cutscene is read.
    fn find_wanted(project: &mut Project, view: u32) -> Result<()> {
        let bank = project.parts.get::<CutsceneBank>()?;
        let shown = project.parts.get::<Self>()?.get(view)?;
        let (Some(wanted), Some(content)) = (shown.wanted, shown.cutscene(bank).and_then(Cutscene::content)) else {
            return Ok(());
        };
        let place = wanted.min(content.cuts.len().saturating_sub(1));
        let cut = content.cuts.get(place).map(|cut| (cut.id, place));
        Self::change(project, view, ViewChange::Active, |view| (view.cut, view.wanted) = (cut, None))
    }

    /// Something that all views show changed, and no document.
    pub(super) fn tell_all(project: &Project) -> Result<()> {
        for (view, _) in project.parts.get::<Self>()?.open_views() {
            emit(project, view, ViewChange::Selection);
        }
        Ok(())
    }
}

/// Runs an edit of the cut that a view shows. `name` is what the user calls it.
pub(super) fn edit_cut<R>(
    project: &mut Project,
    view: u32,
    name: &str,
    change: impl FnOnce(&mut Content, crate::core::NewId, u32) -> Result<R>,
) -> Result<Option<(R, Changes)>> {
    let bank = project.parts.get::<CutsceneBank>()?;
    let shown = project.parts.get::<CutsceneViews>()?.get(view)?.shown(bank).ok_or_else(no_cut)?;
    let (doc, cut) = (shown.cutscene.doc, shown.cut.id);
    bank::edit(project, view, doc, name, |content, new_id| change(content, new_id, cut))
}

/// Only what changed.
pub(super) fn changes<R>(edited: Option<(R, Changes)>) -> Option<Changes> {
    edited.map(|(_, changes)| changes)
}

/// The map that a cutscene's name says it plays in: `s10_00_0020` is in `m10_00_00_00`. Those of the open world don't say it.
pub(super) fn implied_map(cutscene: &str) -> Option<String> {
    let mut parts = cutscene.split('_');
    let (area, block) = (parts.next()?.strip_prefix('s')?, parts.next()?);
    let is_known = area.len() == 2 && parts.next().is_some() && !matches!(area, "60" | "61");
    is_known.then(|| format!("m{area}_{block}_00_00"))
}

fn all_maps(project: &Project) -> Result<Vec<String>> {
    let mut names: Vec<_> = map_names(project.parts.get()?).into_iter().map(str::to_owned).collect();
    names.sort();
    Ok(names)
}

/// For every view that shows the cutscene.
fn choose_map(project: &mut Project, args: ChooseMap) -> Result<()> {
    let bank = project.parts.get::<CutsceneBank>()?;
    let cutscene = project.parts.get::<CutsceneViews>()?.get(args.view)?.cutscene(bank).ok_or_else(no_cut)?;
    let name = cutscene.name.to_ascii_lowercase();
    project.parts.get_mut::<CutsceneViews>()?.maps.insert(name, args.map);
    CutsceneViews::tell_all(project)
}

/// Reads the cutscene that a view shows, then what its cut needs from the Havok files and the maps. What fails is in the queries.
fn read(cx: &TaskContext, view: u32) -> Result<()> {
    let shown = |project: &Project| Ok(project.parts.get::<CutsceneViews>()?.get(view)?.cutscene);
    let Some(doc) = cx.read(shown)? else { return Ok(()) };
    let is_read = bank::open(cx, doc).is_ok();
    cx.edit(|project| {
        // Another one can be shown meanwhile, which has a call of its own
        if shown(project)? != Some(doc) {
            return Ok(());
        }
        emit(project, view, ViewChange::Active);
        CutsceneViews::find_wanted(project, view)
    })?;
    if is_read {
        super::scene::read(cx, view)?;
    }
    Ok(())
}

/// Once, as in C#.
pub(super) fn read_index(cx: &TaskContext) -> Result<()> {
    if cx.read(|project| Ok(project.parts.get::<CutsceneViews>()?.index.is_some()))? {
        return Ok(());
    }
    let index = Arc::new(bank::index(cx)?);
    cx.edit(|project| {
        project.parts.get_mut::<CutsceneViews>()?.index = Some(index);
        CutsceneViews::tell_all(project)
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct OpenCutsceneViews {
    pub views: Vec<u32>,
    pub active: u32,
}

/// What a view shows. It changes with every `view-changed` of the view and with its `docs`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CutscenePanel {
    pub cutscene: Option<ShownCutscene>,
    pub cut: Option<ShownCut>,
    pub search: Search,
    pub property_search: Search,
    /// How many cutscenes there are.
    pub count: usize,
    /// What a new cutscene is made beside: the selected one, or the first.
    pub beside: Option<DocId>,
    pub event: Option<u32>,
    /// The animation resource whose placement is selected.
    pub placement: Option<u32>,
    pub copied_file: Option<CopiedFile>,
    pub copied_cut: Option<CopiedCut>,
    pub docs: Vec<DocId>,
    pub version: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ShownCutscene {
    pub doc: DocId,
    /// Its row in `cutscene/files`.
    pub id: u32,
    pub name: String,
    /// `cutscene/view/read` reads it, and what its cut needs.
    pub needs_read: bool,
    pub is_read: bool,
    pub is_unsaved: bool,
    pub error: Option<AppError>,
    /// The map behind it.
    pub map: Option<String>,
    pub implied_map: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ShownCut {
    pub id: u32,
    pub place: usize,
    pub name: String,
    /// It plays the frames 0 to one less.
    pub frames: i32,
    pub framerate: f32,
    /// The one after it.
    pub next: Option<u32>,
    pub first: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "CopiedCutscene")]
pub struct CopiedFile {
    pub cutscene: DocId,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct CopiedCut {
    pub cut: String,
    pub cutscene: String,
}

fn panel(project: &Project, args: OfView) -> Result<CutscenePanel> {
    let (bank, views) = (project.parts.get::<CutsceneBank>()?, project.parts.get::<CutsceneViews>()?);
    let view = views.get(args.view)?;
    let shown = view.shown(bank);
    let cutscene = view.cutscene(bank).map(|cutscene| ShownCutscene {
        doc: cutscene.doc,
        id: cutscene.doc.0,
        name: cutscene.name.clone(),
        needs_read: match &cutscene.contents {
            Contents::NotRead => !cutscene.is_reverting,
            Contents::Failed(_) => false,
            Contents::Read(_) => shown.is_some_and(|shown| super::scene::needs_read(project, views, &shown)),
        },
        is_read: cutscene.content().is_some(),
        is_unsaved: project.documents().is_unsaved(cutscene.doc),
        error: match &cutscene.contents {
            Contents::Failed(error) => Some(error.clone()),
            Contents::NotRead if cutscene.is_reverting => {
                Some(AppError::refused(words(project, "CUTSCENE_File_Pending_Revert", &[])))
            }
            _ => None,
        },
        map: views.map_of(project, cutscene),
        implied_map: implied_map(&cutscene.name),
    });
    let copied_file = views.copied_file.and_then(|doc| bank.cutscene(doc).ok());
    Ok(CutscenePanel {
        cut: shown.map(|shown| ShownCut {
            id: shown.cut.id,
            place: shown.place,
            name: shown.cut.name.clone(),
            frames: shown.cut.frame_count(),
            framerate: shown.content.framerate(),
            next: shown.content.cuts.get(shown.place + 1).map(|cut| cut.id),
            first: shown.content.cuts.first().map_or(shown.cut.id, |cut| cut.id),
        }),
        search: view.search.clone(),
        property_search: view.property_search.clone(),
        count: bank.cutscenes().count(),
        beside: view.cutscene(bank).or_else(|| bank.cutscenes().next()).map(|cutscene| cutscene.doc),
        event: shown.and_then(|shown| shown.event()).map(|event| event.id),
        placement: shown.and_then(|shown| shown.placement()),
        copied_file: copied_file.map(|cutscene| CopiedFile { cutscene: cutscene.doc, name: cutscene.name.clone() }),
        copied_cut: views
            .copied_cut
            .as_ref()
            .map(|clip| CopiedCut { cut: clip.cut.name.clone(), cutscene: clip.source_name.clone() }),
        docs: cutscene.iter().map(|cutscene| cutscene.doc).collect(),
        cutscene,
        version: project.version(),
    })
}

fn closed() -> AppError {
    AppError::not_found("The view is closed")
}

pub(super) fn emit(project: &Project, view: u32, change: ViewChange) {
    let editor = EDITOR.to_owned();
    project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor, view, change }));
}

#[cfg(test)]
mod tests {
    use super::implied_map;

    #[test]
    fn a_name_says_its_map() {
        assert_eq!(implied_map("s10_01_0020").as_deref(), Some("m10_01_00_00"));
        for none in ["s60_00_0020", "s61_00_0020", "x10_00_0020", "s1_00_0020", "s10_00"] {
            assert_eq!(implied_map(none), None, "{none}");
        }
    }
}
