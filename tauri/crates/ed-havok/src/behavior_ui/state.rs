//! What a view shows of a behavior and has selected in it.

use std::collections::{BTreeMap, HashMap};

use sb_contract::event::{SettingsChanged, ViewChange};
use sb_contract::list::{ListSelection, SelectMode};
use sb_contract::{AppError, Event, HistoryId, Project, Registry, Result};
use sb_edit::Edit;
use sb_havok::ObjectId;
use sb_settings::Settings;
use serde::Deserialize;
use ts_rs::TS;

use super::graph::{GraphState, InGraph};
use super::{BehaviorContents, Shown};
use crate::bank::BEHAVIOR;
use crate::behavior_core::is_modifier;
use crate::doc_model::{gone, HavokDoc, IndexRole, Place};
use crate::editor_ui::{emit, row_now, HavokViews, Node};

pub(super) fn register(r: &mut Registry) {
    r.edit("behavior/contents", |project, args: ShowBehaviorContents| {
        Shown::need(project, args.view)?;
        change(project, args.view, |state| {
            state.contents = args.contents;
            state.graph.is_active = false;
        })
    });
    r.edit("behavior/navigate", |project, args: OfBehaviorObject| {
        let place = Shown::need(project, args.view)?.place(args.object).ok_or_else(gone)?;
        navigate(project, args.view, &place)
    });
    r.edit("behavior/history", |project, args: BehaviorHistory| go(project, args.view, args.is_forward));
    r.edit("behavior/show-modifier", |project, args: OfBehaviorObject| {
        let place = Shown::need(project, args.view)?.place(args.object).ok_or_else(gone)?;
        show_modifier(project, args.view, &place)
    });
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct ShowBehaviorContents {
    view: u32,
    contents: BehaviorContents,
}

/// Something in the behavior that a view shows.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct OfBehaviorObject {
    view: u32,
    object: u32,
}

/// Goes back to the node of the outline that was selected before, or forward again.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct BehaviorHistory {
    view: u32,
    is_forward: bool,
}

/// So many nodes are remembered.
const MOST: usize = 100;

/// Something that was there at a moment, to find it again after other steps.
#[derive(Debug, Clone)]
pub(super) struct Kept {
    place: Place,
    moment: usize,
}

impl Kept {
    pub(super) fn new(doc: &HavokDoc, place: Place) -> Self {
        Self { place, moment: doc.moment() }
    }
}

/// Nothing in it is of another file: it is made anew when one is chosen.
#[derive(Debug, Default)]
pub struct BehaviorState {
    pub(super) contents: BehaviorContents,
    /// The node of the outline, with its row.
    outline: Option<(u32, Kept)>,
    /// Rows of the outline that were opened or closed. Of the others the graphs are open.
    pub(super) folds: HashMap<u32, bool>,
    /// The nodes that were selected in the outline, and which of them is shown.
    history: Vec<Kept>,
    at: usize,
    /// What is selected in the other lists. The last is the one that is shown.
    picked: BTreeMap<BehaviorContents, Vec<Kept>>,
    /// Goes up when something else than a click selected, so that the list shows where it is.
    pub(super) jumps: u32,
    pub(super) graph: GraphState,
}

impl BehaviorState {
    /// Whether there is a node to go back to, or to go forward to. One that was removed is passed over.
    pub(super) fn can_go(&self, shown: &Shown, is_forward: bool) -> bool {
        self.next(shown, is_forward).is_some()
    }

    fn next(&self, shown: &Shown, is_forward: bool) -> Option<usize> {
        let is_there = |at: &usize| shown.now(&self.history[*at]).is_some();
        match is_forward {
            true => (self.at + 1..self.history.len()).find(is_there),
            false => (0..self.at.min(self.history.len())).rev().find(is_there),
        }
    }

    fn remember(&mut self, node: Kept) {
        // A new step drops those that were gone back over
        self.history.truncate(self.at + 1);
        self.history.push(node);
        if self.history.len() > MOST {
            self.history.remove(0);
        }
        self.at = self.history.len() - 1;
    }
}

impl Shown<'_> {
    /// Where something is now. `None` when an edit removed it.
    pub(super) fn now(&self, kept: &Kept) -> Option<Place> {
        Some(self.doc.follow(&kept.place, kept.moment)).filter(|place| self.is_there(place))
    }

    /// What is selected in the outline, with its row.
    pub(super) fn node(&self) -> Option<(u32, Place)> {
        let (row, kept) = self.state.outline.as_ref()?;
        let place = self.now(kept)?;
        Some((row_now(self.project, self.doc, *row, kept.moment)?, place))
    }

    pub(super) fn picked(&self, contents: BehaviorContents) -> Vec<Place> {
        let picked = self.state.picked.get(&contents);
        picked.into_iter().flatten().filter_map(|kept| self.now(kept)).collect()
    }

    /// What the Properties window shows, with its list when it is a name. Nothing for a link of the graph, which is several.
    pub(super) fn edited(&self) -> Option<(Option<IndexRole>, Place)> {
        match self.in_graph() {
            Some(InGraph::State(state)) => Some((None, state)),
            Some(InGraph::Transitions(_)) => None,
            None => Some((self.state.contents.role(), self.chosen()?)),
        }
    }

    /// The one entry of the Contents window that the other panels show.
    pub(super) fn chosen(&self) -> Option<Place> {
        match self.state.contents {
            BehaviorContents::Outline => self.node().map(|(_, place)| place),
            contents => self.picked(contents).pop(),
        }
    }

    /// HavokBehaviorView.GetSelectedObject uses the first selected object
    /// in multi-selection lists. Names and graph transitions aren't generators.
    pub(crate) fn for_viewer(&self) -> Option<Place> {
        match self.in_graph() {
            Some(InGraph::State(place)) => Some(place),
            Some(InGraph::Transitions(_)) => None,
            None => match self.state.contents {
                BehaviorContents::Outline => self.chosen(),
                BehaviorContents::Events | BehaviorContents::Variables => None,
                contents => self.picked(contents).into_iter().next(),
            },
        }
    }

    /// Which rows lead to a node, from its graph on, each with what it stands for.
    fn rows_to(&self, node: &Place) -> Vec<(u32, Place)> {
        let mut path = self.behavior().outline_path(node);
        path.reverse();
        path.push(node.clone());
        let mut rows: Vec<(u32, Place)> = Vec::new();
        for place in path {
            let row = self.row(rows.last().map(|(row, _)| *row), &place);
            rows.push((row, place));
        }
        rows
    }

    pub(super) fn row(&self, parent: Option<u32>, place: &Place) -> u32 {
        let node = Node { doc: self.doc.id, parent, place: place.clone() };
        self.views.outline_rows.id(self.project, &node)
    }
}

pub(super) fn change(project: &mut Project, view: u32, change: impl FnOnce(&mut BehaviorState)) -> Result<()> {
    let history = HistoryId { editor: BEHAVIOR, view };
    project.take_back()?;
    change(&mut project.parts.get_mut::<HavokViews>()?.get_mut(history)?.behavior);
    emit(project, history, ViewChange::Active);
    Ok(())
}

/// Selects a node in the outline, or the nearest one above an object, and opens the tree down to it.
pub(crate) fn navigate(project: &mut Project, view: u32, object: &Place) -> Result<()> {
    let shown = Shown::need(project, view)?;
    let node = shown.behavior().outline_node(object).ok_or_else(gone)?;
    let is_new = shown.node().is_none_or(|(_, place)| place != node);
    let (rows, kept) = (shown.rows_to(&node), Kept::new(shown.doc, node));
    change(project, view, |state| {
        if is_new {
            state.remember(kept.clone());
        }
        state.show(&rows, kept);
    })
}

impl BehaviorState {
    /// Selects the last of these rows, which are below each other.
    fn show(&mut self, rows: &[(u32, Place)], kept: Kept) {
        let Some(((row, _), above)) = rows.split_last() else { return };
        self.folds.extend(above.iter().map(|(row, _)| (*row, true)));
        self.outline = Some((*row, kept));
        self.contents = BehaviorContents::Outline;
        self.graph.is_active = false;
        self.jumps += 1;
    }
}

fn go(project: &mut Project, view: u32, is_forward: bool) -> Result<()> {
    let shown = Shown::need(project, view)?;
    let Some(at) = shown.state.next(&shown, is_forward) else { return Ok(()) };
    let Some(node) = shown.now(&shown.state.history[at]) else { return Ok(()) };
    let (rows, kept) = (shown.rows_to(&node), Kept::new(shown.doc, node));
    change(project, view, |state| {
        state.at = at;
        state.show(&rows, kept);
    })
}

/// A click on a row of the outline, which stays where it is.
pub(super) fn select_node(project: &mut Project, view: u32, row: u32, place: Place) -> Result<()> {
    let shown = Shown::need(project, view)?;
    let is_new = shown.node().is_none_or(|(_, selected)| selected != place);
    let is_node = !shown.behavior().record(&place).is_some_and(is_modifier);
    let kept = Kept::new(shown.doc, place);
    let history = HistoryId { editor: BEHAVIOR, view };
    project.take_back()?;
    let state = &mut project.parts.get_mut::<HavokViews>()?.get_mut(history)?.behavior;
    if is_new && is_node {
        state.remember(kept.clone());
    }
    state.outline = Some((row, kept));
    state.graph.is_active = false;
    emit(project, history, ViewChange::Selection);
    Ok(())
}

/// Selects entries of the list of `contents`, by their ids.
pub(super) fn pick(
    project: &mut Project,
    view: u32,
    contents: BehaviorContents,
    selection: &ListSelection,
    place: impl Fn(&Shown, u32) -> Option<Place>,
) -> Result<()> {
    let shown = Shown::need(project, view)?;
    let chosen: Vec<Place> = selection.ids.iter().filter_map(|id| place(&shown, *id)).collect();
    let active = selection.active.and_then(|id| place(&shown, id)).or_else(|| chosen.last().cloned());
    let mut picked = if selection.mode == SelectMode::Replace { Vec::new() } else { shown.picked(contents) };
    for place in chosen {
        match picked.iter().position(|other| *other == place) {
            Some(index) if selection.mode == SelectMode::Toggle => drop(picked.remove(index)),
            Some(_) => {}
            None => picked.push(place),
        }
    }
    if let Some(index) = picked.iter().position(|place| active.as_ref() == Some(place)) {
        let active = picked.remove(index);
        picked.push(active);
    }
    let kept = picked.into_iter().map(|place| Kept::new(shown.doc, place)).collect();
    let history = HistoryId { editor: BEHAVIOR, view };
    project.take_back()?;
    let state = &mut project.parts.get_mut::<HavokViews>()?.get_mut(history)?.behavior;
    state.picked.insert(contents, kept);
    state.graph.is_active = false;
    emit(project, history, ViewChange::Selection);
    Ok(())
}

/// Shows an entry in its list.
pub(super) fn show_in(project: &mut Project, view: u32, contents: BehaviorContents, place: Place) -> Result<()> {
    let kept = Kept::new(Shown::need(project, view)?.doc, place);
    change(project, view, |state| {
        state.picked.insert(contents, vec![kept]);
        state.contents = contents;
        state.graph.is_active = false;
        state.jumps += 1;
    })
}

/// Shows an event or a variable.
pub(crate) fn show_name(project: &mut Project, view: u32, contents: BehaviorContents, index: i32) -> Result<()> {
    let role = contents.role().ok_or_else(gone)?;
    let shown = Shown::need(project, view)?;
    let is_there = shown.behavior().names(role).is_some_and(|names| names.get(index).is_some());
    let names = shown.names_of(role).filter(|_| is_there);
    let missing = || AppError::not_found(format!("The behavior has no {role:?} {index}"));
    let name = names.zip(usize::try_from(index).ok()).map(|(names, index)| names.item(index));
    show_in(project, view, contents, name.ok_or_else(missing)?)
}

/// Shows an object that an undo changed, unless what is shown has it already. `false` when the view shows all objects, or no
/// behavior.
pub(crate) fn reveal(project: &mut Project, view: HistoryId, object: ObjectId) -> bool {
    let is_shown = |shown: Shown| shown.state.contents != BehaviorContents::Objects;
    if view.editor != BEHAVIOR || !Shown::of(project, view.view).ok().flatten().is_some_and(is_shown) {
        return false;
    }
    if let Err(error) = reveal_object(project, view.view, &object.into()) {
        tracing::warn!("The object that was changed can't be shown: {error}");
    }
    true
}

fn reveal_object(project: &mut Project, view: u32, object: &Place) -> Result<()> {
    let Some(shown) = Shown::of(project, view)? else { return Ok(()) };
    let behavior = shown.behavior();
    let contents = shown.state.contents;
    let chosen = match shown.in_graph() {
        Some(InGraph::State(place)) => Some(place),
        Some(InGraph::Transitions(places)) => places.into_iter().next(),
        None => shown.chosen(),
    };
    // The lists of names and what belongs to them are below the graph, which says nothing about what was changed
    let is_data = matches!(
        behavior.class_name(object),
        "hkbBehaviorGraphStringData" | "hkbBehaviorGraphData" | "hkbVariableValueSet"
    );
    if is_data || !shown.is_there(object) || chosen.as_ref() == Some(object) {
        return Ok(());
    }
    let node = behavior.outline_node(object);
    if node.is_none() || chosen.is_some_and(|chosen| behavior.outline_node(&chosen) == node) {
        return Ok(());
    }
    if contents.role().is_none() && super::objects::members(&shown, contents).contains(object) {
        return show_in(project, view, contents, object.clone());
    }
    navigate(project, view, object)
}

/// Shows a modifier in the outline, below the generator that has it, and the lists between.
pub(crate) fn show_modifier(project: &mut Project, view: u32, modifier: &Place) -> Result<()> {
    let shown = Shown::need(project, view)?;
    let behavior = shown.behavior();
    let mut below = vec![modifier.clone()];
    let generator = loop {
        let holders = behavior.modifier_holders(&below[below.len() - 1]);
        if let Some(generator) = holders.generator {
            break generator;
        }
        // A list can't be in itself, but in a file that was edited it could
        match holders.lists.into_iter().find(|list| !below.contains(list)) {
            Some(list) => below.push(list),
            None => return Err(AppError::not_found("Nothing in the outline has the modifier")),
        }
    };
    let mut rows = shown.rows_to(&generator);
    for place in below.into_iter().rev() {
        rows.push((shown.row(rows.last().map(|(row, _)| *row), &place), place));
    }
    let kept = Kept::new(shown.doc, modifier.clone());
    if !project.shared.get::<Settings>().behavior_editor.BehaviorEditor_Outline_Show_Modifiers {
        project.shared.update(|settings: &mut Settings| {
            settings.behavior_editor.BehaviorEditor_Outline_Show_Modifiers = true;
        });
        let keys = vec!["BehaviorEditor_Outline_Show_Modifiers".to_owned()];
        project.emit(Event::SettingsChanged(SettingsChanged { keys }));
    }
    change(project, view, |state| state.show(&rows, kept))
}
