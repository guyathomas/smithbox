//! A state machine as a graph (`HavokStateMachineGraphView.cs`): which of its states lead to each other, and where each is drawn.
//!
//! Wildcard transitions are no links: in nearly all state machines they lead to every state.

use std::collections::{HashMap, HashSet, VecDeque};

use super::symbols::Behavior;
use crate::doc_model::Place;

/// The transitions from a state to another one, or to itself, by their positions in the list of states.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateLink {
    pub from: usize,
    pub to: usize,
    pub transitions: Vec<Place>,
}

impl Behavior<'_> {
    /// The transitions between `states`, which are those of one state machine.
    pub fn state_links(&self, states: &[Place]) -> Vec<StateLink> {
        let mut positions = HashMap::new();
        for (position, state) in states.iter().enumerate() {
            positions.entry(self.int(state, "stateId")).or_insert(position);
        }
        let mut links: Vec<StateLink> = Vec::new();
        for (from, state) in states.iter().enumerate() {
            let first = links.len();
            let list = state.target_in(self.document, "transitions");
            let transitions = list.map(|list| list.targets_in(self.document, "transitions"));
            for transition in transitions.into_iter().flatten().flatten() {
                let Some(&to) = positions.get(&self.int(&transition, "toStateId")) else { continue };
                match links[first..].iter_mut().find(|link| link.to == to) {
                    Some(link) => link.transitions.push(transition),
                    None => links.push(StateLink { from, to, transitions: vec![transition] }),
                }
            }
        }
        links
    }
}

/// Where each of `count` states is, in columns and rows of equal size. States that are linked go from left to right along their
/// links, one group of them below the other. Those without a link follow as a grid that begins with `start`.
pub fn lay_out(count: usize, links: &[(usize, usize)], start: Option<usize>) -> Vec<(f32, f32)> {
    let mut places = vec![(0.0, 0.0); count];
    let mut next = vec![Vec::new(); count];
    let mut near = vec![Vec::new(); count];
    let mut is_led_to = vec![false; count];
    for &(from, to) in links.iter().filter(|(from, to)| from != to) {
        next[from].push(to);
        is_led_to[to] = true;
        near[from].push(to);
        near[to].push(from);
    }
    for next in &mut next {
        next.sort_unstable();
    }
    let mut is_placed = vec![false; count];
    let mut top = 0.0;
    for first in 0..count {
        if is_placed[first] || near[first].is_empty() {
            continue;
        }
        let group = reachable(first, &near);
        let mut sources: Vec<_> = group.iter().copied().filter(|state| !is_led_to[*state]).collect();
        if sources.is_empty() {
            sources.push(group[0]);
        }
        let mut layers = HashMap::new();
        spread(&sources, &next, &mut layers);
        // What only a circle without a source leads to
        for state in &group {
            spread(&[*state], &next, &mut layers);
        }
        let mut rows = HashMap::<usize, usize>::new();
        for state in group {
            let layer = layers[&state];
            let row = rows.entry(layer).or_default();
            places[state] = (layer as f32, top + *row as f32);
            *row += 1;
            is_placed[state] = true;
        }
        top += rows.into_values().max().unwrap_or(0) as f32 + 0.5;
    }
    let mut rest: Vec<_> = (0..count).filter(|state| !is_placed[*state]).collect();
    rest.sort_by_key(|state| Some(*state) != start);
    // Wider than tall, as the window is
    let columns = ((rest.len() as f64 * 2.0).sqrt().ceil() as usize).max(1);
    for (at, state) in rest.into_iter().enumerate() {
        places[state] = ((at % columns) as f32, top + (at / columns) as f32);
    }
    places
}

/// Everything that links lead to, in order.
fn reachable(first: usize, near: &[Vec<usize>]) -> Vec<usize> {
    let mut found = HashSet::from([first]);
    let mut open = vec![first];
    while let Some(state) = open.pop() {
        open.extend(near[state].iter().copied().filter(|state| found.insert(*state)));
    }
    let mut found: Vec<_> = found.into_iter().collect();
    found.sort_unstable();
    found
}

/// How many links it takes from `starts` to each state that hasn't a layer yet.
fn spread(starts: &[usize], next: &[Vec<usize>], layers: &mut HashMap<usize, usize>) {
    let mut open = VecDeque::new();
    for start in starts {
        if !layers.contains_key(start) {
            layers.insert(*start, 0);
            open.push_back(*start);
        }
    }
    while let Some(state) = open.pop_front() {
        let layer = layers[&state] + 1;
        for next in &next[state] {
            if !layers.contains_key(next) {
                layers.insert(*next, layer);
                open.push_back(*next);
            }
        }
    }
}
