//! Which states of a file its graph shows, and where: in columns, from those that lead to the selected one on the left to those that
//! it leads to on the right.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashSet, VecDeque};

/// So many states are below each other. The others go beside them.
const MOST_ROWS: usize = 10;

/// The states that each state leads to, in the order of its transitions. What no state has isn't in it.
pub type Targets = [Vec<usize>];

/// The column of each state that is shown.
type Columns = BTreeMap<usize, i32>;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Layout {
    /// The states by their index, with the column and the row that each is in.
    pub places: BTreeMap<usize, (usize, usize)>,
    /// How many there was no room for.
    pub hidden_states: usize,
    /// From a state to another one. Those of the selected state aren't in it.
    pub links: Vec<(usize, usize)>,
    pub hidden_links: usize,
}

/// How much one graph can show.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub states: usize,
    pub links: usize,
}

/// The states up to `steps` away from `selected`, or all of them for 0 steps.
pub fn lay_out(targets: &Targets, selected: Option<usize>, steps: usize, limits: Limits) -> Layout {
    let columns = match (steps, selected) {
        (0, _) => all(targets),
        (_, Some(selected)) => around(targets, selected, steps),
        (_, None) => return Layout::default(),
    };
    let hidden_states = columns.len().saturating_sub(limits.states);
    // The selected one, then the nearest
    let mut nearest: Vec<_> = columns.into_iter().collect();
    nearest.sort_by_key(|(state, column)| (Some(*state) != selected, column.abs()));
    nearest.truncate(limits.states);
    let columns: Columns = nearest.into_iter().collect();

    let mut links = Vec::new();
    for (&from, column) in columns.iter().filter(|(state, _)| Some(**state) != selected) {
        let mut seen = HashSet::from([from]);
        for &to in targets[from].iter().filter(|to| seen.insert(**to)) {
            // Around a state only the way to it and from it is shown
            if columns.get(&to).is_some_and(|other| steps == 0 || *other == column + 1) {
                links.push((from, to));
            }
        }
    }
    let hidden_links = links.len().saturating_sub(limits.links);
    if hidden_links > 0 {
        links.sort_by_key(|(from, to)| (Some(*to) != selected, columns[from].abs() + columns[to].abs(), *from, *to));
        links.truncate(limits.links);
    }
    Layout { places: place(&columns), hidden_states, links, hidden_links }
}

fn around(targets: &Targets, selected: usize, steps: usize) -> Columns {
    let mut sources = vec![Vec::new(); targets.len()];
    for (from, targets) in targets.iter().enumerate() {
        for &to in targets.iter().filter(|to| **to != from) {
            sources[to].push(from);
        }
    }
    let mut columns = Columns::from([(selected, 0)]);
    for (next, direction) in [(targets, 1), (&*sources, -1)] {
        let mut last = vec![selected];
        for step in 1..=steps as i32 {
            let near: Vec<_> = last.iter().flat_map(|state| next[*state].iter().copied()).collect();
            last = near;
            last.retain(|state| match columns.contains_key(state) {
                true => false,
                false => columns.insert(*state, step * direction).is_none(),
            });
        }
    }
    columns
}

/// In layers from the states that nothing leads to, which the game enters by itself.
fn all(targets: &Targets) -> Columns {
    let mut is_led_to = vec![false; targets.len()];
    targets.iter().flatten().for_each(|to| is_led_to[*to] = true);
    let mut columns = Columns::new();
    let entered: Vec<_> = (0..targets.len()).filter(|state| !is_led_to[*state]).collect();
    spread(targets, &entered, &mut columns);
    // What only a circle leads to
    (0..targets.len()).for_each(|state| spread(targets, &[state], &mut columns));
    columns
}

fn spread(targets: &Targets, starts: &[usize], columns: &mut Columns) {
    let mut open: VecDeque<_> = starts.iter().copied().filter(|state| !columns.contains_key(state)).collect();
    columns.extend(open.iter().map(|state| (*state, 0)));
    while let Some(state) = open.pop_front() {
        let column = columns[&state] + 1;
        let mut next = targets[state].clone();
        next.sort_unstable();
        for state in next {
            if let Entry::Vacant(free) = columns.entry(state) {
                free.insert(column);
                open.push_back(state);
            }
        }
    }
}

fn place(columns: &Columns) -> BTreeMap<usize, (usize, usize)> {
    let mut groups = BTreeMap::<i32, Vec<usize>>::new();
    for (state, column) in columns {
        groups.entry(*column).or_default().push(*state);
    }
    let mut places = BTreeMap::new();
    let mut first = 0;
    for (column, states) in groups {
        let parts: Vec<_> = states.chunks(MOST_ROWS).collect();
        for (at, part) in parts.iter().enumerate() {
            // On the left the first ones are the nearest, too
            let at = if column < 0 { parts.len() - 1 - at } else { at };
            places.extend(part.iter().enumerate().map(|(row, state)| (*state, (first + at, row))));
        }
        first += parts.len();
    }
    places
}
