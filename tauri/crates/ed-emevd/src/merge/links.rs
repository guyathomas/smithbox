//! Event calls resolve in the calling file, then in the game's shared files, in order. This same
//! rule drives dependency notices, transitive inclusion, free IDs and retargeting incoming lines.
use std::collections::{HashMap, HashSet};

use sb_contract::{AppError, Result};
use sb_core::merge::editor::{EditorPlan, Row};
use sb_core::merge::{Item, MergeChoice, MergeKind, MergeNotice};

use super::engine::{Delta, Level, What};
use super::{Events, Target};

type Plan = EditorPlan<Events>;
type Entry = Item<Row<Delta>>;

pub(super) struct Context {
    shared: Vec<u32>,
    all: Vec<u32>,
    pub mine: HashMap<u32, HashSet<i64>>,
    pub theirs: HashMap<u32, HashSet<i64>>,
}

impl Context {
    pub fn new(shared: Vec<u32>, all: Vec<u32>) -> Self {
        Self { shared, all, mine: HashMap::new(), theirs: HashMap::new() }
    }

    pub fn scope(&self, file: u32) -> Vec<u32> {
        if self.shared.contains(&file) {
            return self.all.clone();
        }
        let mut files = self.shared.clone();
        files.push(file);
        files
    }

    fn resolve(&self, file: u32, id: i64) -> Option<u32> {
        std::iter::once(file)
            .chain(self.shared.iter().copied())
            .find(|file| self.theirs.get(file).is_some_and(|ids| ids.contains(&id)))
    }

    fn available(&self, file: u32, id: i64, reserved: &[(u32, i64)]) -> bool {
        !reserved.iter().any(|&(other, new)| {
            new == id && (file == other || self.shared.contains(&file) || self.shared.contains(&other))
        }) && self.scope(file).into_iter().all(|f| {
            self.mine.get(&f).is_some_and(|ids| !ids.contains(&id))
                && !self.theirs.get(&f).is_some_and(|ids| ids.contains(&id))
        })
    }
}

impl Target {
    pub fn suggest(&self, original: i64, reserved: &[(u32, i64)]) -> Option<i64> {
        if self.context.scope(self.id).iter().any(|file| !self.context.mine.contains_key(file)) {
            return None;
        }
        (1..=100_000)
            .map_while(|offset| original.checked_add(offset))
            .take_while(|&id| id <= u32::MAX as i64)
            .find(|&id| id >= 0 && self.context.available(self.id, id, reserved))
    }

    fn resolve(&self, id: i64) -> Option<u32> {
        self.context.resolve(self.id, id)
    }
}

fn assigned(entry: &Entry) -> Option<i64> {
    entry.of.new_id.as_ref()?.parse().ok()
}

pub(super) fn new_id(plan: &Plan, item: u32, value: &str) -> Result<String> {
    let id = value
        .trim()
        .parse::<u32>()
        .map(i64::from)
        .map_err(|_| AppError::invalid("Use an event ID from 0 through 4294967295"))?;
    let mut reserved = vec![];
    let mut target = None;
    for group in &plan.groups {
        for row in &group.items {
            if row.id == item && row.of.new_id.is_some() {
                target = Some(&group.of.target);
            } else if let Some(new) = assigned(row) {
                reserved.push((group.of.target.id, new));
            }
        }
    }
    let target = target.ok_or_else(|| AppError::invalid("Only events added on both sides can be renumbered"))?;
    if !target.context.available(target.id, id, &reserved) {
        return Err(AppError::conflict(format!("Event ID {id} is already in use or could not be checked")));
    }
    Ok(id.to_string())
}

/// The complete set of active New ID choices. Excluded files contribute neither edits nor redirects.
pub(super) fn renumbered(plan: &Plan) -> impl Iterator<Item = (&Target, &Delta, i64)> {
    plan.groups.iter().filter(|g| g.is_included).flat_map(|group| {
        group
            .items
            .iter()
            .filter(|entry| entry.choice == MergeChoice::Theirs)
            .filter_map(|entry| Some((&group.of.target, &entry.of.change, assigned(entry)?)))
    })
}

pub(super) fn redirects(plan: &Plan, caller: &Target) -> HashMap<i64, i64> {
    renumbered(plan)
        .filter_map(|(target, change, new)| {
            let old = change.dependency()?;
            (caller.resolve(old)? == target.id).then_some((old, new))
        })
        .collect()
}

fn dependencies(plan: &Plan) -> HashMap<u32, Vec<u32>> {
    let mut events = HashMap::new();
    for group in &plan.groups {
        for item in &group.items {
            if let Some(id) = item.of.change.dependency() {
                events.insert((group.of.target.id, id), item.id);
            }
        }
    }
    let mut calls = HashMap::<_, Vec<_>>::new();
    for group in &plan.groups {
        for item in &group.items {
            for &id in item.of.change.calls() {
                let Some(file) = group.of.target.resolve(id) else { continue };
                if let Some(&target) = events.get(&(file, id)).filter(|&&target| target != item.id) {
                    calls.entry(item.id).or_default().push(target);
                }
            }
        }
    }
    calls
}

pub(super) fn missing(plan: &Plan) -> Vec<MergeNotice> {
    let mut labels = HashMap::new();
    let mut taken = HashSet::new();
    let calls = dependencies(plan);
    for group in &plan.groups {
        for item in &group.items {
            labels.insert(item.id, format!("{} → {}", group.of.name, item.of.name));
            if group.is_included && item.choice == MergeChoice::Theirs {
                taken.insert(item.id);
            }
        }
    }
    let mut warnings = vec![];
    for (id, needs) in calls {
        if !taken.contains(&id) {
            continue;
        }
        for target in needs.into_iter().filter(|id| !taken.contains(id)) {
            warnings.push(format!("{} → {}", labels[&id], labels[&target]));
        }
    }
    if warnings.is_empty() {
        return vec![];
    }
    warnings.sort();
    vec![MergeNotice { text: format!("Calls to events left out: {}", warnings.len()), details: warnings.join("\n") }]
}

pub(super) fn after_choice(plan: &mut Plan, items: Option<&[u32]>, choice: MergeChoice) {
    let touched = |item: &Entry| items.map_or(item.kind == MergeKind::Conflict, |ids| ids.contains(&item.id));
    let mut pending = vec![];
    let mut additions = HashSet::new();
    for group in &mut plan.groups {
        let mut bodies = HashSet::new();
        let mut hunks = HashSet::new();
        for item in &group.items {
            if item.kind == MergeKind::Added {
                additions.insert(item.id);
            }
            if !touched(item) {
                continue;
            }
            if choice == MergeChoice::Theirs {
                pending.push(item.id);
            }
            match &item.of.change.0 {
                What::Event(event, Level::Merged(_)) => {
                    bodies.insert(event.id);
                }
                What::Event(event, Level::Lines(_)) => {
                    hunks.insert(event.id);
                }
                _ => {}
            }
        }
        for item in &mut group.items {
            match &item.of.change.0 {
                What::Event(event, Level::Merged(_)) if hunks.contains(&event.id) && choice != MergeChoice::Mine => {
                    item.choice = MergeChoice::Theirs;
                    pending.push(item.id);
                }
                What::Event(event, Level::Lines(_)) if bodies.contains(&event.id) && choice == MergeChoice::Mine => {
                    item.choice = MergeChoice::Mine;
                }
                _ => {}
            }
        }
    }
    if pending.is_empty() {
        return;
    }
    let calls = dependencies(plan);
    let mut included = HashSet::new();
    while let Some(id) = pending.pop() {
        for &other in calls.get(&id).into_iter().flatten() {
            if additions.contains(&other) && included.insert(other) {
                pending.push(other);
            }
        }
    }
    for group in &mut plan.groups {
        for item in &mut group.items {
            if included.contains(&item.id) {
                group.is_included = true;
                item.choice = MergeChoice::Theirs;
            }
        }
    }
}
