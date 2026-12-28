use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::{AppError, DocId, Event, Part, Project, Registry, Result, VanillaStatus};
use sb_edit::Edit;
use sb_fxmodel::fx_model::{usage, FxEffect, ItemId};
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use ts_rs::TS;

use super::list::RowIds;
use super::{alias_of, can_revert};
use crate::core::{open_effect, FxBank, FxEntry, IndexState, LoadState, EDITOR};
use crate::edits::{history, notes, FxFavorites, FxLookups};
use crate::ui_tree::{unfold_to, TreeState};

/// The open views and which of them links use (`FxViewHandler.cs`, `FxSelection.cs`).
#[derive(Debug)]
pub struct FxViews {
    /// A closed one leaves a gap, which the next new one takes.
    views: Vec<Option<FxView>>,
    active: u32,
    /// The effect that a link asked for while they weren't found yet.
    wanted: Option<i32>,
}

impl Part for FxViews {}

/// What a view has selected. It can be gone meanwhile; [`FxViews::shown`] and [`FxViews::picked`] leave that out, and it is
/// there again when an undo brings it back.
#[derive(Debug, Clone, Default)]
pub struct FxView {
    /// The version of an effect that the tree shows.
    shown: Option<DocId>,
    /// The main versions of the effects that are selected in the list, that of the shown one among them.
    picked: Vec<DocId>,
    /// The part of the shown effect that is selected in its tree.
    item: Option<ItemId>,
    pub(crate) tree: TreeState,
    /// Goes up when something else than a click selected the effect, so that the list shows where it is.
    jumps: u32,
}

impl Default for FxViews {
    fn default() -> Self {
        Self { views: vec![Some(FxView::default())], active: 0, wanted: None }
    }
}

pub(super) fn register(r: &mut Registry) {
    r.query("fx/views", |project, (): ()| {
        let views = project.parts.get::<FxViews>()?;
        Ok(views.open_views().map(|(view, _)| view).collect::<Vec<_>>())
    });
    r.edit("fx/view/open", |project, (): ()| FxViews::open(project));
    r.edit("fx/view/close", |project, args: OfFxView| FxViews::close(project, args.view));
    r.edit("fx/view/activate", |project, args: OfFxView| {
        let views = project.parts.get_mut::<FxViews>()?;
        views.get(args.view)?;
        views.active = args.view;
        Ok(())
    });
    r.query("fx/view/info", |project, args: OfFxView| info(project, args.view));
    r.edit("fx/view/select-version", |project, args: SelectFxVersion| {
        FxViews::select_version(project, args.view, args.doc)
    });
    r.edit("fx/view/select-item", |project, args: SelectFxItem| FxViews::select_item(project, args.view, args.item));
    r.edit("fx/view/go", |project, args: GoToFx| {
        FxViews::jump(project, args.view, args.id)?;
        match args.place {
            Some(place) => select_place(project, args.view, &place),
            None => Ok(()),
        }
    });
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfFxView {
    pub view: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct SelectFxVersion {
    view: u32,
    doc: DocId,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct SelectFxItem {
    view: u32,
    /// Null for nothing.
    #[ts(type = "number | null")]
    item: Option<ItemId>,
}

/// Shows an effect in the view, and where in it.
#[derive(Debug, Clone, Deserialize, TS)]
struct GoToFx {
    view: u32,
    id: i32,
    place: Option<PlaceInEffect>,
}

/// A part of an effect by where it is, so that it can be named before the effect is open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(rename = "PlaceInFx")]
pub enum PlaceInEffect {
    /// A node, or an action of it or of one of its configs: `0/2/1`, nothing for the root.
    Node { path: String, config: Option<usize>, action: Option<usize> },
    /// An action of an older game's effect, by its number among all of them.
    Action { index: usize },
}

impl FxView {
    pub fn item(&self) -> Option<ItemId> {
        self.item
    }
}

impl FxViews {
    /// The view that follows links and receives external edits.
    pub fn active(&self) -> Result<u32> {
        self.get(self.active)?;
        Ok(self.active)
    }

    /// `NotFound` when it is closed.
    pub fn get(&self, view: u32) -> Result<&FxView> {
        self.views.get(view as usize).and_then(Option::as_ref).ok_or_else(closed)
    }

    pub(crate) fn get_mut(&mut self, view: u32) -> Result<&mut FxView> {
        self.views.get_mut(view as usize).and_then(Option::as_mut).ok_or_else(closed)
    }

    /// The numbers of the open views.
    pub fn open_views(&self) -> impl Iterator<Item = (u32, &FxView)> {
        (0..).zip(&self.views).filter_map(|(number, view)| Some((number, view.as_ref()?)))
    }

    /// The version of an effect that a view shows, if it is in the project.
    pub fn shown(project: &Project, view: u32) -> Result<Option<&FxEntry>> {
        let shown = project.parts.get::<Self>()?.get(view)?.shown;
        let bank = project.parts.get::<FxBank>()?;
        Ok(shown.and_then(|doc| bank.entry(doc).ok()).filter(|entry| bank.has(entry.id())))
    }

    /// The main versions of the selected effects, by rising id.
    pub fn picked(project: &Project, view: u32) -> Result<Vec<&FxEntry>> {
        let picked = &project.parts.get::<Self>()?.get(view)?.picked;
        let bank = project.parts.get::<FxBank>()?;
        let mut picked: Vec<_> =
            picked.iter().filter(|doc| bank.has(**doc)).map(|doc| bank.entry(*doc)).collect::<Result<_>>()?;
        picked.sort_by_key(|entry| entry.effect_id());
        Ok(picked)
    }

    /// The version of an effect that is meant when the user points at its row: the one that the view shows, else the main one.
    pub fn version_in(project: &Project, view: u32, doc: DocId) -> Result<DocId> {
        let shown = Self::shown(project, view)?.filter(|shown| shown.versions().contains(&doc));
        Ok(shown.map_or(doc, FxEntry::id))
    }

    /// The new view is the active one.
    fn open(project: &mut Project) -> Result<u32> {
        let views = project.parts.get_mut::<Self>()?;
        let free = views.views.iter().position(Option::is_none).unwrap_or(views.views.len());
        if free == views.views.len() {
            views.views.push(None);
        }
        views.views[free] = Some(FxView::default());
        views.active = free as u32;
        emit(project, free as u32, ViewChange::Opened);
        Ok(free as u32)
    }

    /// The last one can't be closed. What was done in the view can't be undone any more.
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
        crate::merge::forget(project, view);
        crate::core::close_unused(project)?;
        emit(project, view, ViewChange::Closed);
        Ok(())
    }

    /// Selects effects by their main versions. `shown` is the one that was clicked. It is opened; if that fails, the reason is
    /// in the log and in what the view shows.
    pub(super) fn select(project: &mut Project, view: u32, picked: Vec<DocId>, shown: Option<DocId>) -> Result<()> {
        let old = project.parts.get::<Self>()?.get(view)?.shown;
        let bank = project.parts.get::<FxBank>()?;
        // A click on the row of the effect keeps the version that was chosen
        let of_same =
            |main: DocId| old.filter(|old| bank.entry(main).is_ok_and(|entry| entry.versions().contains(old)));
        let shown = shown.map(|main| of_same(main).unwrap_or(main));
        let view_state = project.parts.get_mut::<Self>()?.get_mut(view)?;
        view_state.picked = picked;
        if shown != old {
            project.take_back()?;
            Self::show(project, view, shown)?;
        }
        if let Some(shown) = shown {
            let id = project.parts.get::<FxBank>()?.entry(shown)?.effect_id();
            FxFavorites::visit(project, id);
        }
        emit(project, view, ViewChange::Selection);
        Ok(())
    }

    fn show(project: &mut Project, view: u32, shown: Option<DocId>) -> Result<()> {
        let state = project.parts.get_mut::<Self>()?.get_mut(view)?;
        state.shown = shown;
        state.item = None;
        state.tree = state.tree.of_other_effect();
        if let Some(shown) = shown {
            // The reason stays with the effect, and the log has it
            if open_effect(project, shown).is_ok() {
                notes(project, shown)?;
            }
        }
        Ok(())
    }

    pub(crate) fn select_version(project: &mut Project, view: u32, doc: DocId) -> Result<()> {
        project.parts.get::<FxBank>()?.entry(doc)?;
        project.take_back()?;
        Self::show(project, view, Some(doc))?;
        emit(project, view, ViewChange::Selection);
        Ok(())
    }

    /// Selects a part of the shown effect.
    pub fn select_item(project: &mut Project, view: u32, item: Option<ItemId>) -> Result<()> {
        let state = project.parts.get_mut::<Self>()?.get_mut(view)?;
        let is_other = std::mem::replace(&mut state.item, item) != item;
        if is_other {
            state.tree.property = None;
        }
        if unfold_to(project, view)? {
            emit(project, view, ViewChange::Active);
        }
        if is_other {
            // A value that is still dragged is that of the old one
            project.take_back()?;
            emit(project, view, ViewChange::Selection);
        }
        Ok(())
    }

    /// Selects an effect by its number and lets the list show it.
    pub fn jump(project: &mut Project, view: u32, id: i32) -> Result<()> {
        let bank = project.parts.get::<FxBank>()?;
        bank.check_indexed()?;
        let Some(doc) = bank.get(id).map(FxEntry::id) else {
            let message = crate::edits::text_of(project)("FX_Jump_Not_Found", &[&bank.stem_for(id)]);
            return Err(AppError::not_found(message));
        };
        project.parts.get_mut::<Self>()?.get_mut(view)?.jumps += 1;
        Self::select(project, view, vec![doc], Some(doc))
    }

    /// Follows a link, which is what comes after `fx/`: `select/<id of an effect>`, in the active view. Before the effects are
    /// found it waits for them.
    pub(crate) fn navigate(project: &mut Project, command: &[&str]) -> Result<()> {
        let id = match command {
            ["select", id] => id.trim().parse::<i32>().ok(),
            _ => None,
        };
        let unknown = || AppError::unsupported(format!("There is no \"fx/{}\"", command.join("/")));
        let id = id.ok_or_else(unknown)?;
        let views = project.parts.get_mut::<Self>()?;
        let active = views.active;
        if project.parts.get::<FxBank>()?.is_indexed() {
            return Self::jump(project, active, id);
        }
        project.parts.get_mut::<Self>()?.wanted = Some(id);
        Ok(())
    }

    pub(super) fn show_wanted(project: &mut Project) {
        let Ok(views) = project.parts.get_mut::<Self>() else { return };
        let (wanted, active) = (views.wanted.take(), views.active);
        let Some(wanted) = wanted else { return };
        if let Err(error) = Self::jump(project, active, wanted) {
            tracing::warn!("{error}");
        }
    }

    /// The parts of an effect that was read again are others.
    pub(super) fn forget_items(project: &mut Project, doc: DocId) {
        let Ok(views) = project.parts.get_mut::<Self>() else { return };
        for view in views.views.iter_mut().flatten() {
            view.tree.hidden.retain(|(other, _)| *other != doc);
            if view.shown == Some(doc) {
                view.item = None;
                view.tree = view.tree.of_other_effect();
            }
        }
        if let Err(error) = notes(project, doc) {
            tracing::warn!("{error}");
        }
        Self::announce(project);
    }

    /// Something that all lists show is another, for which there is no event of its own.
    pub(crate) fn announce(project: &Project) {
        let Ok(views) = project.parts.get::<Self>() else { return };
        for (number, _) in views.open_views() {
            emit(project, number, ViewChange::Active);
        }
    }
}

/// Selects a part of the effect that the view shows. If it isn't there any more, the effect alone stays selected.
fn select_place(project: &mut Project, view: u32, place: &PlaceInEffect) -> Result<()> {
    let effect = FxViews::shown(project, view)?.and_then(FxEntry::effect);
    let item = effect.and_then(|effect| item_at(effect, place));
    FxViews::select_item(project, view, item)
}

/// The deepest part that is there: the node if it has no such action. None if the path leads nowhere.
fn item_at(effect: &FxEffect, place: &PlaceInEffect) -> Option<ItemId> {
    match place {
        PlaceInEffect::Node { path, config, action } => {
            let mut item = effect.root()?;
            for index in path.split('/').filter(|part| !part.is_empty()) {
                item = *effect.node(item)?.children.get(index.parse::<usize>().ok()?)?;
            }
            let node = effect.node(item)?;
            let config = config.and_then(|config| node.configs.as_ref()?.get(config));
            let actions = config.map_or(&node.actions, |config| &config.actions);
            Some(action.and_then(|action| actions.get(action)).copied().unwrap_or(item))
        }
        PlaceInEffect::Action { index } => usage::actions(effect).get(*index).map(|action| action.id),
    }
}

fn closed() -> AppError {
    AppError::not_found("The view is closed")
}

pub(crate) fn emit(project: &Project, view: u32, change: ViewChange) {
    let (editor, project_id) = (EDITOR.to_owned(), project.id);
    project.emit(Event::ViewChanged(ViewChanged { project: project_id, editor, view, change }));
}

/// What the panels of a view show of it.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxViewInfo")]
struct ViewInfo {
    /// Whether the effects are found. Otherwise `fx/index` has to run, unless `error` says why there are none.
    is_indexed: bool,
    error: Option<AppError>,
    /// The number of effects.
    count: usize,
    /// Of the game's effect files, with the dot.
    extension: String,
    /// One of the games up to Bloodborne, whose effects have no project check.
    is_older: bool,
    /// Whether `fx/lookups/scan` ran.
    is_scanned: bool,
    shown: Option<Shown>,
    /// The selected effects, by rising id.
    picked: Vec<Row>,
    #[ts(type = "number | null")]
    item: Option<ItemId>,
    /// Another number when the list has to show where the effect is.
    jumps: u32,
    /// The row of the shown effect in the list, and that of the binder above it when they are grouped by these.
    row: Option<u32>,
    heading: Option<u32>,
}

/// The effect that the tree and the inspector show.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ShownFx")]
struct Shown {
    doc: DocId,
    id: i32,
    name: String,
    alias: String,
    /// Another number whenever the effect is another than before.
    revision: u32,
    /// Why it can't be read.
    error: Option<AppError>,
    /// More than one only in Demon's Souls.
    versions: Vec<Version>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "FxVersion")]
struct Version {
    doc: DocId,
    /// The names of the binders that have it.
    label: String,
}

/// An effect in the list, with what its menu has to know.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxRow")]
pub(super) struct Row {
    pub doc: DocId,
    pub id: i32,
    pub name: String,
    pub alias: String,
    pub has_versions: bool,
    pub is_open: bool,
    pub is_favorite: bool,
    /// Whether one of its versions can be reverted to the game's.
    pub can_revert: bool,
    /// The same for the one that the view shows, which can also be compared with it.
    pub can_compare: bool,
}

impl Row {
    pub fn of(project: &Project, shown: Option<&FxEntry>, favorites: &HashSet<i32>, main: &FxEntry) -> Result<Self> {
        let bank = project.parts.get::<FxBank>()?;
        let version = shown.filter(|shown| shown.versions().contains(&main.id())).unwrap_or(main);
        Ok(Self {
            doc: main.id(),
            id: main.effect_id(),
            name: main.stem().to_owned(),
            alias: alias_of(project, main.effect_id()),
            has_versions: main.versions().len() > 1,
            is_open: version.effect().is_some(),
            is_favorite: favorites.contains(&main.effect_id()),
            can_revert: bank.versions_of(main).any(|version| can_revert(project, version)),
            can_compare: can_revert(project, version) || version.vanilla() == VanillaStatus::Modified,
        })
    }
}

fn info(project: &Project, view: u32) -> Result<ViewInfo> {
    let (bank, state) = (project.parts.get::<FxBank>()?, project.parts.get::<FxViews>()?.get(view)?);
    let shown = FxViews::shown(project, view)?;
    let favorites = FxFavorites::known(project);
    let picked = FxViews::picked(project, view)?;
    let picked = picked.into_iter().map(|entry| Row::of(project, shown, &favorites, entry)).collect::<Result<_>>()?;
    let versions = |entry: &FxEntry| {
        let version = |entry: &FxEntry| Version { doc: entry.id(), label: entry.version_label() };
        bank.versions_of(entry).map(version).collect()
    };
    let has_item =
        |item: &ItemId| shown.and_then(FxEntry::effect).is_some_and(|effect| effect.kind_of(*item).is_some());
    let is_grouped = project.shared.get::<Settings>().fx_editor.FxEditor_EffectList_Group_By_Binder;
    let main = shown.and_then(|shown| bank.versions_of(shown).next());
    let ids = project.parts.get::<RowIds>()?;
    let binder = main.and_then(|main| main.binders().first()).map(|place| place.path()).filter(|_| is_grouped);
    Ok(ViewInfo {
        is_indexed: bank.is_indexed(),
        error: match bank.index_state() {
            IndexState::Failed(error) => Some(error.clone()),
            IndexState::Unread | IndexState::Done => None,
        },
        count: bank.effects().count(),
        extension: bank.format().extension().to_owned(),
        is_older: bank.format().is_ffx(),
        is_scanned: FxLookups::of(project).is_some(),
        shown: shown.map(|entry| Shown {
            doc: entry.id(),
            id: entry.effect_id(),
            name: entry.stem().to_owned(),
            alias: alias_of(project, entry.effect_id()),
            revision: entry.revision(),
            error: match entry.load_state() {
                LoadState::Failed(error) => Some(error.clone()),
                LoadState::Unread | LoadState::Open(_) => None,
            },
            versions: versions(entry),
        }),
        picked,
        item: state.item.filter(has_item),
        jumps: state.jumps,
        row: main.map(|main| match binder {
            Some(binder) => ids.effect(project, binder, main.id()),
            None => main.id().0,
        }),
        heading: binder.map(|binder| ids.heading(project, binder)),
    })
}
