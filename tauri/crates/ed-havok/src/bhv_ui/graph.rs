//! The states of a file as a graph (`BhvGraphWindow.cs`). The selected state has a line for each of its transitions, in the order in
//! which the game tries them: the last in the file first.

use sb_contract::{DocId, Registry};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::graph_layout::{lay_out, Limits};
use super::meaning::FieldsOf;
use super::records::{animation_of, incoming_counts, read_i16, read_i32, tae_animation};
use super::transitions::condition_text;
use super::{number, selection, shown, words};
use crate::bhv_backend::labels::state_label;
use crate::bhv_backend::{preamble_state_slots, BhvBank, BhvPlace};
use sb_scripts::bhv::v12;

/// More can't be told apart. C# has 60 states and 100 links, as its renderer can't draw more.
const LIMITS: Limits = Limits { states: 100, links: 300 };
/// Files with up to so many states are shown whole when nothing else was chosen.
const SMALL: usize = 40;

pub(super) fn register(r: &mut Registry) {
    r.query("bhv/graph", |project, args: ShowBhvGraph| {
        let Some(file) = shown(project)? else { return Ok(None) };
        let (bhv, selected) = (&**file.bhv(), selection(project).state());
        let count = bhv.states.len();
        let selected = selected.filter(|state| *state < count);
        let steps = match args.steps {
            Some(steps) if steps > 0 || count <= LIMITS.states => steps.min(2),
            _ if count <= SMALL => 0,
            _ => 1,
        };
        let index = |target: i32| usize::try_from(target).ok().filter(|state| *state < count);
        let next = |state: &sb_scripts::bhv::State| {
            state.transitions.iter().filter_map(|transition| index(transition.target_state_index)).collect()
        };
        let targets: Vec<Vec<usize>> = bhv.states.iter().map(next).collect();
        let layout = lay_out(&targets, selected, steps, LIMITS);

        let slots = preamble_state_slots(bhv).filter_map(|offset| read_i16(&bhv.preamble, offset));
        let entered: Vec<_> = slots.filter_map(|state| index(state.into())).collect();
        let incoming = incoming_counts(bhv);
        let words = words(project);
        let bank = project.parts.get::<BhvBank>()?;
        let binder = &bank.binder_of(file.id)?.name;
        let of = FieldsOf { project, words: &words, enums: bank.enums(), bhv, binder, file: file.name() };
        let tip = |state: usize, transition: usize| {
            let item = &bhv.states[state].transitions[transition];
            let [from, to] = [number(state), item.target_state_index].map(|state| state_label(bhv, state, &words));
            let mut lines = vec![words.format("BHV_Graph_Link_TT", &[&transition, &from, &to])];
            let matrix = read_i32(&item.params, v12::PARAMS_CHANGE_STATE_MATRIX_ID).filter(|_| bhv.version >= 10);
            lines.extend(
                matrix
                    .filter(|matrix| *matrix != 0)
                    .map(|matrix| words.format("BHV_TransitionView_Matrix", &[&matrix])),
            );
            let place = |condition| BhvPlace::Condition { state, transition, condition };
            lines.extend((0..item.conditions.len()).filter_map(|condition| condition_text(&of, place(condition))));
            lines.join("\n")
        };
        let node = |(&state, &(column, row)): (&usize, &(usize, usize))| {
            let item = &bhv.states[state];
            let object = file.object(BhvPlace::State { state })?;
            // The one to try first is the last
            let transitions = item.transitions.iter().enumerate().rev().filter_map(|(transition, item)| {
                Some(BhvGraphTransition {
                    object: file.object(BhvPlace::Transition { state, transition })?,
                    index: transition,
                    target: item.target_state_index,
                    conditions: item.conditions.len(),
                    tip: if selected == Some(state) { tip(state, transition) } else { String::new() },
                })
            });
            Some(BhvGraphState {
                object,
                index: state,
                label: state_label(bhv, number(state), &words),
                id: item.id.into(),
                kind: item.kind.into(),
                animation: tae_animation(bhv, animation_of(item)),
                incoming: incoming[state],
                is_in_preamble: entered.contains(&state),
                transitions: transitions.collect(),
                column,
                row,
            })
        };
        Ok(Some(BhvGraph {
            doc: file.id,
            count,
            steps,
            most_states: LIMITS.states,
            most_links: LIMITS.links,
            selected,
            states: layout.places.iter().filter_map(node).collect(),
            links: layout.links,
            hidden_states: layout.hidden_states,
            hidden_links: layout.hidden_links,
        }))
    });
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct ShowBhvGraph {
    /// How far from the selected state, at most 2. 0 for all states. Null for what suits the file.
    steps: Option<usize>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BhvGraph {
    doc: DocId,
    /// How many states the file has.
    count: usize,
    /// What is shown: `steps` as it was asked for, or another number when that isn't possible.
    steps: usize,
    /// Files with more can't be shown whole.
    most_states: usize,
    most_links: usize,
    /// The index of the selected state.
    selected: Option<usize>,
    states: Vec<BhvGraphState>,
    /// From one state to the other, by their index. Those of the selected state aren't in it, as each of its transitions has a link.
    links: Vec<(usize, usize)>,
    /// How many states and links there was no room for.
    hidden_states: usize,
    hidden_links: usize,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BhvGraphState {
    object: u32,
    index: usize,
    label: String,
    id: i32,
    kind: i32,
    /// The TAE animation that it plays.
    animation: Option<i32>,
    /// How many transitions lead to it.
    incoming: usize,
    is_in_preamble: bool,
    /// In the order in which the game tries them.
    transitions: Vec<BhvGraphTransition>,
    column: usize,
    row: usize,
}

#[derive(Debug, Clone, Serialize, TS)]
struct BhvGraphTransition {
    object: u32,
    index: usize,
    target: i32,
    conditions: usize,
    /// All there is to say about one of the selected state. Empty for others.
    tip: String,
}
