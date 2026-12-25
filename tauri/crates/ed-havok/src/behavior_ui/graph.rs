//! The Graph window: a state machine with its states and what leads from one to the other (`HavokStateMachineGraphView.cs`).
//!
//! It shows the state machine that the selection of the Contents window is in, or one that was opened in it. What is selected in it
//! is shown by the Properties window until something is selected in the other one.

use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::event::ViewChange;
use sb_contract::{
    Action, DocId, HistoryId, Project, PropertyEdit, PropertyProvider, PropertyRow, Registry, Result, Target,
};
use sb_edit::Edit;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::info::BehaviorCrumb;
use super::objects::members;
use super::state::Kept;
use super::{properties, BehaviorContents, OfBehaviorView, Shown};
use crate::bank::BEHAVIOR;
use crate::behavior_core::{is_state_machine, lay_out};
use crate::doc_model::{gone, HavokDoc, HavokDocs, IndexRole, Place};
use crate::editor_ui::{emit, text, HavokViews};
use crate::properties_ui::object_action;

/// The source of the properties of a link.
pub(super) const LINK: &str = "behavior/link";

pub(super) fn register(r: &mut Registry) {
    r.query("behavior/graph/view", |project, args: OfBehaviorView| {
        Ok(Shown::of(project, args.view)?.map(|shown| view(&shown)))
    });
    r.query("behavior/graph", |project, args: OfStateMachine| {
        let shown = Shown::need(project, args.view)?;
        let machine = shown.place(args.machine).ok_or_else(gone)?;
        Ok(graph(&shown, &machine))
    });
    r.edit("behavior/graph/open", |project, args: OfStateMachine| {
        let shown = Shown::need(project, args.view)?;
        let place = |id| shown.place(id).filter(|place| shown.behavior().record(place).is_some_and(is_state_machine));
        let machine = Kept::new(shown.doc, place(args.machine).ok_or_else(gone)?);
        let before = shown.machine().map(|machine| Kept::new(shown.doc, machine));
        change(project, args.view, |graph| {
            graph.opened_from.extend(before);
            *graph = GraphState {
                machine: Some(machine),
                is_pinned: true,
                opened_from: std::mem::take(&mut graph.opened_from),
                ..GraphState::default()
            };
        })
    });
    r.edit("behavior/graph/back", |project, args: OfBehaviorView| {
        let shown = Shown::need(project, args.view)?;
        let mut opened_from = shown.state.graph.opened_from.clone();
        while let Some(machine) = opened_from.pop() {
            if shown.now(&machine).is_some() {
                let graph =
                    GraphState { machine: Some(machine), is_pinned: true, opened_from, ..GraphState::default() };
                return change(project, args.view, |state| *state = graph);
            }
        }
        Ok(())
    });
    r.edit("behavior/graph/follow", |project, args: FollowSelection| {
        let shown = Shown::need(project, args.view)?;
        let machine = shown.machine().map(|machine| Kept::new(shown.doc, machine));
        change(project, args.view, |graph| {
            graph.machine = machine;
            graph.is_pinned = !args.follows;
        })
    });
    r.edit("behavior/graph/select", |project, args: SelectInGraph| {
        let shown = Shown::need(project, args.view)?;
        let kept = |id: u32| shown.place(id).map(|place| Kept::new(shown.doc, place)).ok_or_else(gone);
        let state = args.state.map(kept).transpose()?;
        let transitions = args.transitions.into_iter().map(kept).collect::<Result<Vec<_>>>()?;
        let machine = shown.machine().map(|machine| Kept::new(shown.doc, machine));
        change(project, args.view, |graph| {
            // Else what was selected would come back with another state machine
            graph.machine = machine;
            graph.is_active = state.is_some() || !transitions.is_empty();
            graph.state = state;
            graph.transitions = transitions;
        })
    });
    r.provider(LINK, Arc::new(LinkProperties));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct OfStateMachine {
    view: u32,
    machine: u32,
}

/// Whether the graph shows the state machine of what is selected in the Contents window.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "FollowBehaviorSelection")]
struct FollowSelection {
    view: u32,
    follows: bool,
}

/// A state, the transitions of a link, both for a link that is only drawn as long as the state is selected, or nothing.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SelectInBehaviorGraph")]
struct SelectInGraph {
    view: u32,
    state: Option<u32>,
    transitions: Vec<u32>,
}

/// What the graph of a view shows.
#[derive(Debug, Default)]
pub(super) struct GraphState {
    /// The one that was shown last. Unless it is pinned, the selection says which one is shown.
    machine: Option<Kept>,
    is_pinned: bool,
    opened_from: Vec<Kept>,
    /// Both are of `machine`.
    state: Option<Kept>,
    transitions: Vec<Kept>,
    /// Whether the Properties window shows what is selected here.
    pub(super) is_active: bool,
}

fn change(project: &mut Project, view: u32, change: impl FnOnce(&mut GraphState)) -> Result<()> {
    let history = HistoryId { editor: BEHAVIOR, view };
    project.take_back()?;
    change(&mut project.parts.get_mut::<HavokViews>()?.get_mut(history)?.behavior.graph);
    emit(project, history, ViewChange::Selection);
    Ok(())
}

/// What the Properties window shows of the graph.
pub(super) enum InGraph {
    State(Place),
    /// All of a link.
    Transitions(Vec<Place>),
}

impl Shown<'_> {
    /// The state machine that the graph shows.
    fn machine(&self) -> Option<Place> {
        let graph = &self.state.graph;
        let last = graph.machine.as_ref().and_then(|machine| self.now(machine));
        if graph.is_pinned && last.is_some() {
            return last;
        }
        let behavior = self.behavior();
        let owner = |place: Place| behavior.owning_state_machine(&place);
        let selected = self.chosen().filter(|_| self.state.contents.role().is_none());
        // An event or a variable is in none
        let found = selected.and_then(owner).or_else(|| self.node().and_then(|(_, node)| owner(node)));
        found.or(last).or_else(|| members(self, BehaviorContents::StateMachines).into_iter().next())
    }

    /// The state and the transitions that are selected in the graph.
    fn selected_in_graph(&self) -> (Option<Place>, Vec<Place>) {
        let graph = &self.state.graph;
        let last = graph.machine.as_ref().and_then(|machine| self.now(machine));
        if last.is_none() || last != self.machine() {
            return (None, Vec::new());
        }
        let state = graph.state.as_ref().and_then(|state| self.now(state));
        (state, graph.transitions.iter().filter_map(|transition| self.now(transition)).collect())
    }

    /// `None` when the Properties window shows what is selected in the Contents window.
    pub(super) fn in_graph(&self) -> Option<InGraph> {
        if !self.state.graph.is_active {
            return None;
        }
        match self.selected_in_graph() {
            (state, transitions) if transitions.is_empty() => state.map(InGraph::State),
            (_, transitions) => Some(InGraph::Transitions(transitions)),
        }
    }
}

/// Which state machine the graph shows, and what is selected in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorGraphView {
    pub doc: DocId,
    /// Null in a file without any.
    pub machine: Option<BehaviorCrumb>,
    /// The state machines above it, the outermost first.
    pub path: Vec<BehaviorCrumb>,
    pub can_go_back: bool,
    pub follows: bool,
    pub state: Option<u32>,
    pub transitions: Vec<u32>,
}

fn view(shown: &Shown) -> BehaviorGraphView {
    let behavior = shown.behavior();
    let machine = shown.machine();
    let mut path = machine.as_ref().map(|machine| behavior.outline_path(machine)).unwrap_or_default();
    path.reverse();
    path.retain(|node| behavior.record(node).is_some_and(is_state_machine));
    let (state, transitions) = shown.selected_in_graph();
    BehaviorGraphView {
        doc: shown.doc.id,
        machine: machine.map(|machine| shown.crumb(&machine)),
        path: path.iter().map(|node| shown.crumb(node)).collect(),
        can_go_back: shown.state.graph.opened_from.iter().any(|machine| shown.now(machine).is_some()),
        follows: !shown.state.graph.is_pinned,
        state: state.map(|state| shown.id(&state)),
        transitions: transitions.iter().map(|transition| shown.id(transition)).collect(),
    }
}

/// The states of a state machine. It changes with the document.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct BehaviorGraph {
    pub states: Vec<BehaviorGraphState>,
    pub links: Vec<BehaviorGraphLink>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorGraphState {
    pub object: u32,
    pub name: String,
    pub label: String,
    /// What it plays, with what that is.
    pub generator: Option<String>,
    /// The state machine that it plays.
    pub machine: Option<u32>,
    pub is_start: bool,
    /// The transitions to it from every other state.
    pub wildcards: Vec<BehaviorGraphTransition>,
    /// Where it is, in columns and rows as large as the largest state.
    pub x: f32,
    pub y: f32,
}

/// The transitions from one state to another, by their positions in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct BehaviorGraphLink {
    pub from: usize,
    pub to: usize,
    pub transitions: Vec<BehaviorGraphTransition>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct BehaviorGraphTransition {
    pub object: u32,
    /// The name of its event, or `#` and the number of one that has none.
    pub event: String,
}

fn graph(shown: &Shown, machine: &Place) -> BehaviorGraph {
    let behavior = shown.behavior();
    let states: Vec<_> = behavior.states(machine).collect();
    let events = behavior.names(IndexRole::Event).unwrap_or_default();
    let transition = |place: &Place| {
        let event = behavior.int(place, "eventId");
        let name = events.get(event).map_or_else(|| format!("#{event}"), str::to_owned);
        BehaviorGraphTransition { object: shown.id(place), event: name }
    };
    let links = behavior.state_links(&states);
    let pairs: Vec<_> = links.iter().map(|link| (link.from, link.to)).collect();
    let id = |state: &Place| behavior.int(state, "stateId");
    let start = behavior.int(machine, "startStateId");
    let places = lay_out(states.len(), &pairs, states.iter().position(|state| id(state) == start));
    let mut wildcards = HashMap::<_, Vec<_>>::new();
    for place in behavior.wildcards(machine) {
        wildcards.entry(behavior.int(&place, "toStateId")).or_default().push(transition(&place));
    }
    let states = states.iter().zip(places).map(|(state, (x, y))| {
        let generator = state.target_in(behavior.document, "generator");
        BehaviorGraphState {
            object: shown.id(state),
            name: behavior.text(state, "name").to_owned(),
            label: behavior.outline_label(state),
            generator: generator
                .as_ref()
                .map(|generator| format!("{}: {}", behavior.outline_tag(generator), behavior.text(generator, "name"))),
            machine: generator
                .filter(|generator| behavior.record(generator).is_some_and(is_state_machine))
                .map(|machine| shown.id(&machine)),
            is_start: id(state) == start,
            wildcards: wildcards.get(&id(state)).cloned().unwrap_or_default(),
            x,
            y,
        }
    });
    BehaviorGraph {
        states: states.collect(),
        links: links
            .iter()
            .map(|link| BehaviorGraphLink {
                from: link.from,
                to: link.to,
                transitions: link.transitions.iter().map(transition).collect(),
            })
            .collect(),
    }
}

/// The fields of all transitions of a link, each below a row of its own. The path of a field begins with the position of the
/// transition in the target: `0.m_eventId`.
struct LinkProperties;

fn transition_of<'a>(project: &'a Project, target: &Target, at: usize) -> Result<(&'a HavokDoc, Place)> {
    let id = *target.objects.get(at).ok_or_else(gone)?;
    let docs = project.parts.get::<HavokDocs>()?;
    let (doc, place) = match docs.find(id) {
        Some((doc, object)) => (doc, Place::from(object)),
        None => project.parts.get::<HavokViews>()?.parts.find(docs, id).ok_or_else(gone)?,
    };
    if !place.exists(doc.document()) {
        return Err(gone());
    }
    Ok((doc, place))
}

impl PropertyProvider for LinkProperties {
    fn rows(&self, project: &Project, target: &Target, open: &[String]) -> Result<Vec<PropertyRow>> {
        let mut rows = Vec::new();
        for at in 0..target.objects.len() {
            let (doc, place) = transition_of(project, target, at)?;
            let label = text(project, "HAVOK_GraphView_Transition", &[&at.to_string()]);
            rows.extend(properties::group(project, (doc, &place), target.view, &at.to_string(), label, open)?);
        }
        Ok(rows)
    }

    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        let (at, path) = edit.path().split_once('.').ok_or_else(gone)?;
        let (doc, place) = transition_of(project, target, at.parse().map_err(|_| gone())?)?;
        object_action(project, doc, &place, &properties::at_path(edit, path.to_owned()))
    }

    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>> {
        Ok(vec![transition_of(project, target, 0)?.0.id])
    }

    fn options(&self, project: &Project, name: &str) -> Result<Vec<sb_contract::props::Choice>> {
        crate::properties_ui::object_options(project, name)
    }
}
