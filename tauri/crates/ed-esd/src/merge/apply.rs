//! The same staged edits serve the ESD Editor and full mod merger. Build against the current
//! state after checking each changed part against the original analysis.
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

use indexmap::IndexMap;
use sb_contract::{AppError, Result};
use sb_core::merge::MergeKind;

use super::engine::{Change, Level, Script};
use super::lists::{Guard, Lists};
use super::slots;
use crate::esd_core::compare::{same_header, Comparison, Copier};
use crate::esd_core::{Editing, EsdModel};

#[derive(Clone)]
pub(super) struct Selected {
    pub change: Change,
    pub new_id: Option<i64>,
}

#[derive(Default)]
pub(super) struct Report {
    pub applied: usize,
    pub warnings: Vec<String>,
}

fn current(live: &EsdModel, script: &Script, mine: &EsdModel, item: &Selected) -> bool {
    let cmp = Comparison::new(live, mine);
    match item.change.level {
        Level::File | Level::Hunk(..) => false,
        Level::Properties => same_header(&live.header, &mine.header),
        Level::Machine(mid) => {
            if item.new_id.is_some_and(|new| live.machine(new).is_some()) {
                return false;
            }
            let target = script.ids.machine(mid);
            if target != mid {
                return live.machine(target).is_none();
            }
            match (live.machine(mid), mine.machine(mid)) {
                (Some(now), Some(old)) => cmp.machine(now, old),
                (None, None) => true,
                _ => false,
            }
        }
        Level::State(mid, sid) | Level::Merged(mid, sid) => {
            let Some(machine) = live.machine(mid) else { return false };
            let target = script.ids.state(mid, sid);
            if target != sid {
                return !machine.contains_key(&target);
            }
            match (machine.get(&sid), Script::state(mine, mid, sid)) {
                (Some(&now), Some(old)) => cmp.state(now, old),
                (None, None) => true,
                _ => false,
            }
        }
    }
}

fn put<T>(list: &mut IndexMap<i64, T>, id: i64, value: T, preceding: impl Iterator<Item = i64>) {
    if let Some(at) = list.get_mut(&id) {
        *at = value;
        return;
    }
    let mut preceding = preceding.peekable();
    let at = if preceding.peek().is_none() {
        0
    } else {
        preceding.find_map(|before| list.get_index_of(&before)).map_or(list.len(), |i| i + 1)
    };
    list.shift_insert(at, id, value);
}

fn preceding<T>(order: &IndexMap<i64, T>, id: i64) -> impl Iterator<Item = i64> + '_ {
    let index = order.get_index_of(&id).unwrap_or_default();
    order.keys().take(index).copied().rev()
}

fn inconsistent() -> AppError {
    AppError::conflict("The ESD no longer matches the analysis")
}

pub(super) fn apply(edit: &mut Editing, script: &Script, selected: &[Selected]) -> Result<Report> {
    let (Some(mine), Some(other)) = (&script.mine, &script.other) else { return Err(inconsistent()) };
    let mut report = Report::default();
    let mut hunks = HashSet::new();
    let mut work = vec![];
    let mut merged = vec![];
    for item in selected {
        if let Level::Hunk(mid, sid, n) = item.change.level {
            hunks.insert((mid, sid, n));
            continue;
        }
        if current(edit, script, mine, item) {
            work.push(item);
        } else {
            match item.change.level {
                Level::Machine(mid) if script.ids.machine(mid) != mid => return Err(inconsistent()),
                Level::State(mid, sid) if script.ids.state(mid, sid) != sid => return Err(inconsistent()),
                _ => report.warnings.push(format!("Stale: {}", item.change.level.label())),
            }
        }
    }
    work.sort_by_key(|item| match item.change.level {
        Level::Properties => 0,
        Level::State(..) | Level::Merged(..) => 1,
        Level::Machine(_) => 2,
        _ => 3,
    });
    let mut copier = Copier::new(other, &script.ids);
    let mut removed = BTreeMap::<i64, BTreeSet<i64>>::new();
    let mut removed_machines = vec![];
    for item in work {
        let level = item.change.level;
        match level {
            Level::Properties => {
                let current = edit.header_mut();
                let alignment = current.end_alignment;
                let padding = std::mem::take(&mut current.padding);
                *current = other.header.clone();
                current.end_alignment = alignment;
                current.padding = padding;
            }
            Level::State(mid, sid) if item.change.kind == MergeKind::Removed => {
                removed.entry(mid).or_default().insert(sid);
                continue;
            }
            Level::Machine(mid) if item.change.kind == MergeKind::Removed => {
                removed_machines.push(mid);
                continue;
            }
            Level::State(mid, sid) | Level::Merged(mid, sid) => {
                let incoming = other.machine(mid).ok_or_else(inconsistent)?;
                let os = *incoming.get(&sid).ok_or_else(inconsistent)?;
                let fresh = if matches!(level, Level::Merged(..)) {
                    let base = script.base.as_ref().ok_or_else(inconsistent)?;
                    let vs = Script::state(base, mid, sid).ok_or_else(inconsistent)?;
                    let ms = Script::state(edit, mid, sid).ok_or_else(inconsistent)?;
                    // Re-align to the live arena. Its object IDs differ if the file was closed
                    // during analysis or an undo restored a structurally identical state.
                    let lists = Lists::compare([base, edit, other], [vs, ms, os], &script.ids, mid)
                        .map_err(AppError::invalid)?;
                    let mut built = lists.build(edit, &mut copier, mid, &|n| hunks.contains(&(mid, sid, n)));
                    if let Some(catalog) = script.catalog.as_deref().filter(|_| item.change.fix_slots) {
                        slots::fix(edit, &mut built, ms, catalog);
                    }
                    let id = edit.add_state(built);
                    let original = Script::state(mine, mid, sid).ok_or_else(inconsistent)?;
                    merged.push((mid, sid, [vs, original, os], id));
                    id
                } else {
                    copier.state(edit, os, mid)
                };
                let table = edit.machine_mut(mid).ok_or_else(inconsistent)?;
                let before = preceding(incoming, sid).map(|id| script.ids.state(mid, id));
                put(table, script.ids.state(mid, sid), fresh, before);
            }
            Level::Machine(mid) => {
                let copy = copier.machine(edit, mid).ok_or_else(inconsistent)?;
                let new = item.new_id.unwrap_or_else(|| script.ids.machine(mid));
                let before = preceding(other.machines(), mid).map(|id| script.ids.machine(id));
                let before = item.new_id.map(|_| mid).into_iter().chain(before);
                put(edit.machines_mut(), new, Arc::new(copy), before);
            }
            Level::Hunk(..) | Level::File => continue,
        }
        report.applied += 1;
    }
    for (mid, mut gone) in removed {
        // If something that stays starts one of these states, that state must stay too. Repeat
        // until stable so a whole cycle can leave together but no dangling transition is created.
        let states = edit.machine(mid).ok_or_else(inconsistent)?;
        loop {
            let before = gone.len();
            for (&sid, &state) in states {
                if gone.contains(&sid) {
                    continue;
                }
                for target in edit.targets(state) {
                    if gone.remove(&target) {
                        report.warnings.push(format!("{}: Still_Targeted", Level::State(mid, target).label()));
                    }
                }
            }
            if gone.len() == before {
                break;
            }
        }
        report.applied += gone.len();
        if !gone.is_empty() {
            let list = edit.machine_mut(mid).ok_or_else(inconsistent)?;
            list.retain(|sid, _| !gone.contains(sid));
        }
    }
    for mid in removed_machines {
        let called =
            edit.machines().iter().any(|(&id, m)| id != mid && m.values().any(|&s| edit.callees(s).contains(&mid)));
        if called {
            report.warnings.push(format!("{}: Still_Called", Level::Machine(mid).label()));
        } else {
            edit.machines_mut().shift_remove(&mid);
            report.applied += 1;
        }
    }
    if let Some(base) = script.base.as_deref() {
        let mut guards = BTreeMap::new();
        for (mid, sid, states, built) in merged {
            let guard = guards
                .entry(mid)
                .or_insert_with(|| Guard::new([base, mine, other], &script.ids, mid, script.catalog.as_deref()));
            if !guard.resolved(sid, states, edit, built) {
                return Err(AppError::conflict(format!(
                    "{}: these choices introduce an invalid command or link",
                    Level::Merged(mid, sid).label()
                )));
            }
        }
    }
    Ok(report)
}
