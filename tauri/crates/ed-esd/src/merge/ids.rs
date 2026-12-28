//! Sub-machines count down from x0. Distinct additions can be copied under fresh numbers and
//! all calls/transitions in their source are compared and copied as if they already had them.
use crate::esd_core::compare::{Comparison, Renumbering};
use crate::esd_core::layout::{sub_machine, SUB_MACHINES, SUB_MACHINE_TOP};
use crate::esd_core::EsdModel;

pub(super) fn prepare(v: &EsdModel, m: &EsdModel, o: &EsdModel) -> Renumbering {
    let mut ids = Renumbering::default();
    let candidates: Vec<_> = o
        .machines()
        .iter()
        .filter_map(|(&id, machine)| {
            (sub_machine(id).is_some() && v.machine(id).is_none()).then_some((id, m.machine(id)?, &**machine))
        })
        .collect();
    let mut next = [v, m, o]
        .into_iter()
        .flat_map(|file| file.machines().keys().copied().filter_map(sub_machine))
        .max()
        .map_or(0, |n| n + 1);
    loop {
        let before = ids.machines.len();
        for &(id, mine, other) in &candidates {
            if next >= SUB_MACHINES {
                break;
            }
            if !ids.machines.contains_key(&id) && !Comparison::renumbered(m, o, &ids, id).machine(mine, other) {
                ids.machines.insert(id, SUB_MACHINE_TOP - next);
                next += 1;
            }
        }
        if ids.machines.len() == before {
            break;
        }
    }
    for (&mid, other) in o.machines() {
        let (Some(base), Some(mine)) = (v.machine(mid), m.machine(mid)) else { continue };
        let states: Vec<_> = other
            .iter()
            .filter_map(|(&id, &state)| (!base.contains_key(&id)).then_some((id, *mine.get(&id)?, state)))
            .collect();
        if states.is_empty() {
            continue;
        }
        let mut next = base.keys().chain(mine.keys()).chain(other.keys()).copied().max().unwrap_or(0);
        let max = if m.header.long_format { i64::MAX } else { i64::from(i32::MAX) };
        loop {
            let mut changed = false;
            for &(id, ms, os) in &states {
                if next >= max {
                    break;
                }
                if ids.state(mid, id) == id && !Comparison::renumbered(m, o, &ids, mid).state(ms, os) {
                    next += 1;
                    ids.states.entry(mid).or_default().insert(id, next);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }
    ids
}

pub(super) fn entry(id: i64) -> bool {
    (1000..SUB_MACHINE_TOP - SUB_MACHINES).contains(&id)
}

pub(super) fn uncalled(model: &EsdModel, mid: i64) -> bool {
    model.machines().values().all(|machine| machine.values().all(|&state| !model.callees(state).contains(&mid)))
}
