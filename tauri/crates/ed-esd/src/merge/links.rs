//! State transitions and script calls inside one ESD. Only automatic additions are included
//! transitively. A conflicting entry machine requires the user's own decision.
use std::collections::{HashMap, HashSet};

use sb_contract::{AppError, Result};
use sb_core::merge::{MergeChoice, MergeKind, MergeNotice};

use super::engine::Level;
use super::{ids, Group, Plan};

fn links(group: &Group) -> HashMap<u32, Vec<u32>> {
    let script = &group.of.target.script;
    let Some(o) = &script.other else { return HashMap::new() };
    let ids = &script.ids;
    let mut added = HashMap::new();
    for row in group.items.iter().filter(|row| row.kind == MergeKind::Added) {
        let target = match row.of.change.level {
            Level::Machine(mid) => Level::Machine(ids.machine(mid)),
            Level::State(mid, sid) => Level::State(mid, ids.state(mid, sid)),
            _ => continue,
        };
        added.insert(target, row.id);
    }
    let mut links = HashMap::new();
    if added.is_empty() {
        return links;
    }
    for item in &group.items {
        let mut needs = vec![];
        let mut need = |level| {
            if let Some(&id) = added.get(&level).filter(|&&id| id != item.id) {
                if !needs.contains(&id) {
                    needs.push(id)
                }
            }
        };
        match item.of.change.level {
            Level::State(mid, sid) | Level::Merged(mid, sid) => {
                let Some(&state) = o.machine(mid).and_then(|m| m.get(&sid)) else { continue };
                for target in o.targets(state) {
                    need(Level::State(mid, ids.state(mid, target)));
                }
                for call in o.callees(state) {
                    need(Level::Machine(ids.machine(call)));
                }
            }
            Level::Machine(mid) => {
                let Some(machine) = o.machine(mid) else { continue };
                for &state in machine.values() {
                    for call in o.callees(state) {
                        need(Level::Machine(ids.machine(call)));
                    }
                }
            }
            _ => {}
        }
        if !needs.is_empty() {
            links.insert(item.id, needs);
        }
    }
    links
}

pub(super) fn after_choice(plan: &mut Plan, items: Option<&[u32]>, choice: MergeChoice) {
    for group in &mut plan.groups {
        let mut bodies = HashSet::new();
        let mut hunks = HashSet::new();
        let mut stack = vec![];
        for row in &group.items {
            if !items.map_or(row.kind == MergeKind::Conflict, |ids| ids.contains(&row.id)) {
                continue;
            }
            if choice == MergeChoice::Theirs {
                stack.push(row.id)
            }
            match row.of.change.level {
                Level::Hunk(mid, sid, _) => {
                    hunks.insert((mid, sid));
                }
                Level::Merged(mid, sid) => {
                    bodies.insert((mid, sid));
                }
                _ => {}
            }
        }
        for row in &mut group.items {
            match row.of.change.level {
                Level::Hunk(mid, sid, _) if choice == MergeChoice::Mine && bodies.contains(&(mid, sid)) => {
                    row.choice = MergeChoice::Mine
                }
                Level::Merged(mid, sid) if choice != MergeChoice::Mine && hunks.contains(&(mid, sid)) => {
                    row.choice = MergeChoice::Theirs;
                    stack.push(row.id);
                }
                _ => {}
            }
        }
        if stack.is_empty() {
            continue;
        }
        let deps = links(group);
        let mut visited = HashSet::new();
        while let Some(id) = stack.pop() {
            if visited.insert(id) {
                if let Some(next) = deps.get(&id) {
                    stack.extend_from_slice(next);
                }
            }
        }
        for row in &mut group.items {
            if visited.contains(&row.id) {
                row.choice = MergeChoice::Theirs;
            }
        }
    }
}

pub(super) fn missing(plan: &Plan) -> Vec<MergeNotice> {
    let mut warnings = vec![];
    for group in plan.groups.iter().filter(|g| g.is_included) {
        let deps = links(group);
        let index: HashMap<_, _> = group.items.iter().map(|item| (item.id, item)).collect();
        for item in group.items.iter().filter(|row| row.choice == MergeChoice::Theirs) {
            for target in deps.get(&item.id).into_iter().flatten() {
                let target = index[target];
                if target.choice != MergeChoice::Theirs {
                    warnings.push(format!("{} · {} → {}", group.of.name, item.of.name, target.of.name));
                }
            }
        }
    }
    if warnings.is_empty() {
        return vec![];
    }
    vec![MergeNotice { text: format!("Missing dependencies: {}", warnings.len()), details: warnings.join("\n") }]
}

pub(super) fn new_id(plan: &Plan, item: u32, value: &str) -> Result<String> {
    let Some(group) = plan.groups.iter().find(|g| g.items.iter().any(|it| it.id == item && it.of.new_id.is_some()))
    else {
        return Err(AppError::invalid("Only an uncalled entry machine can be given a new ID"));
    };
    let id = value
        .trim()
        .parse::<i64>()
        .ok()
        .filter(|&id| ids::entry(id))
        .ok_or_else(|| AppError::invalid("Use an entry machine ID of 1000 or above"))?;
    if group.of.target.script.entry_ids().contains(&id)
        || group
            .items
            .iter()
            .any(|it| it.id != item && it.of.new_id.as_deref().and_then(|s| s.parse::<i64>().ok()) == Some(id))
    {
        return Err(AppError::conflict(format!("Machine ID {id} is already in use")));
    }
    Ok(id.to_string())
}
