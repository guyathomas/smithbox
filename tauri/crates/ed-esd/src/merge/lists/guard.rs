//! Before previewing a list merge, check both all-mine and all-theirs layouts against the
//! machines and states available after the additions. Existing problems are allowed.
use std::collections::{HashMap, HashSet};
use std::mem::{discriminant, Discriminant};

use crate::esd_core::catalog::KindCatalog;
use crate::esd_core::checks::{ProblemKind, Surroundings};
use crate::esd_core::compare::{Comparison, Copier, Renumbering};
use crate::esd_core::{Editing, EsdModel, StateId};

use super::{Lists, Result};

type Issues = HashMap<Discriminant<ProblemKind>, usize>;

fn issues(model: &EsdModel, mid: i64, sid: i64, id: StateId, catalog: Option<&KindCatalog>) -> Issues {
    let around = Surroundings {
        esd: model,
        has_state: &|s| model.machine(mid).is_some_and(|states| states.contains_key(&s)),
        has_machine: &|m| model.machine(m).is_some(),
        catalog,
    };
    let mut counts = Issues::new();
    for failure in around.check(mid, sid, &model[id]) {
        *counts.entry(discriminant(&failure.kind)).or_default() += 1;
    }
    counts
}

fn allowed([cv, cm, co]: [&Issues; 3], actual: &Issues) -> bool {
    actual.iter().all(|(kind, &count)| {
        let [v, m, o] = [cv, cm, co].map(|counts| counts.get(kind).copied().unwrap_or(0));
        count <= m.max(o).max((m + o).saturating_sub(v))
    })
}

fn slots(model: &EsdModel, state: StateId, catalog: &KindCatalog) -> HashMap<i64, usize> {
    let mut seen = HashMap::new();
    for slot in model.talk_list_slots(state, catalog) {
        *seen.entry(slot).or_default() += 1;
    }
    seen
}

pub(in crate::merge) struct Guard<'a> {
    models: [&'a EsdModel; 3],
    ids: &'a Renumbering,
    mid: i64,
    catalog: Option<&'a KindCatalog>,
    machines: HashSet<i64>,
    states: HashSet<i64>,
}

impl<'a> Guard<'a> {
    pub fn new(models: [&'a EsdModel; 3], ids: &'a Renumbering, mid: i64, catalog: Option<&'a KindCatalog>) -> Self {
        let [v, m, o] = models;
        let mut machines: HashSet<_> = m.machines().keys().copied().collect();
        for &id in o.machines().keys() {
            if ids.machines.contains_key(&id) || v.machine(id).is_none() {
                machines.insert(ids.machine(id));
            }
        }
        let mut states: HashSet<_> = m.machine(mid).into_iter().flat_map(|m| m.keys().copied()).collect();
        for &id in o.machine(mid).into_iter().flat_map(|m| m.keys()) {
            if ids.state(mid, id) != id || !v.machine(mid).is_some_and(|m| m.contains_key(&id)) {
                states.insert(ids.state(mid, id));
            }
        }
        Self { models, ids, mid, catalog, machines, states }
    }

    /// Individual hunk choices can combine two otherwise safe results into an invalid state.
    /// Check the layout again after applying every change, including the actual dependencies.
    pub fn resolved(&self, sid: i64, state: [StateId; 3], result: &EsdModel, built: StateId) -> bool {
        let [cv, cm, co] = std::array::from_fn(|i| issues(self.models[i], self.mid, sid, state[i], self.catalog));
        allowed([&cv, &cm, &co], &issues(result, self.mid, sid, built, self.catalog))
    }

    /// Return None for a state which would be identical to mine already.
    pub fn check(&self, sid: i64, state: [StateId; 3], lists: &Lists) -> Result<Option<Vec<i64>>> {
        let [_, m, o] = self.models;
        let [cv, cm, co] = std::array::from_fn(|i| issues(self.models[i], self.mid, sid, state[i], self.catalog));
        let mut warnings = vec![];
        let mut scratch = m.clone();
        let mut next = scratch.local_ids();
        for take in [false, true] {
            let mut edit = Editing::new(&mut scratch, &mut next);
            let mut copier = Copier::new(o, self.ids);
            let built = lists.build(&mut edit, &mut copier, self.mid, &|_| take);
            let id = edit.add_state(built);
            let around = Surroundings {
                esd: &edit,
                has_state: &|s| self.states.contains(&s),
                has_machine: &|m| self.machines.contains(&m),
                catalog: self.catalog,
            };
            let mut counts = Issues::new();
            for issue in around.check(self.mid, sid, &edit[id]) {
                *counts.entry(discriminant(&issue.kind)).or_default() += 1;
            }
            if !allowed([&cv, &cm, &co], &counts) {
                return Err("Adds_Problem");
            }
            if !take {
                if let Some(catalog) = self.catalog {
                    let mine = slots(m, state[1], catalog);
                    let theirs = slots(o, state[2], catalog);
                    for (slot, count) in slots(&edit, id, catalog) {
                        let prev = |seen: &HashMap<_, _>| seen.get(&slot).copied().unwrap_or(0);
                        if count > 1 && count > prev(&mine).max(prev(&theirs)) {
                            warnings.push(slot);
                        }
                    }
                    warnings.sort_unstable();
                }
                if lists.hunks.is_empty() && Comparison::new(m, &edit).state(state[1], id) {
                    return Ok(None);
                }
            }
            if lists.hunks.is_empty() {
                break;
            }
        }
        Ok(Some(warnings))
    }
}
