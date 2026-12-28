//! Replay selected rows against a fresh copy of the destination. Check the whole animation
//! before using any event index, once for all choices in that animation.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use sb_scripts::tae::{Animation, Tae};

use super::engine::{Part, Section};
use super::events;
use crate::tae_data::{animations_equal, headers_equal};

#[derive(Default)]
pub(super) struct Applied {
    pub count: usize,
    pub stale: usize,
    pub header: bool,
    pub animations: BTreeSet<i64>,
    /// Existing events survive a partial edit even if events in front of them were removed.
    pub origins: HashMap<i64, Vec<Option<usize>>>,
    pub replaced: BTreeSet<i64>,
}

fn unique(file: &Tae) -> HashMap<i64, Option<usize>> {
    let mut found = HashMap::new();
    for (at, a) in file.animations.iter().enumerate() {
        found.entry(a.id).and_modify(|index| *index = None).or_insert(Some(at));
    }
    found
}

fn properties(to: &mut Animation, from: &Animation) {
    to.mini_header.clone_from(&from.mini_header);
    to.anim_file_name.clone_from(&from.anim_file_name);
}

pub(super) fn apply(live: &mut Tae, mine: &Tae, other: &Tae, chosen: &[&Part]) -> Applied {
    let mut report = Applied::default();
    let mut by_animation = BTreeMap::new();
    for &part in chosen {
        match part {
            Part::Header => {
                if !headers_equal(live, mine) {
                    report.stale += 1;
                    continue;
                }
                live.id = other.id;
                live.event_bank = other.event_bank;
                live.skeleton_name.clone_from(&other.skeleton_name);
                live.sib_name.clone_from(&other.sib_name);
                live.flags = other.flags;
                report.count += 1;
                report.header = true;
            }
            Part::Animation(id, _) | Part::Event(id, _) => by_animation.entry(*id).or_insert_with(Vec::new).push(part),
        }
    }
    let [before, current, theirs] = [mine, &*live, other].map(unique);
    let mut deleted = BTreeSet::new();
    let mut added = vec![];
    for (id, parts) in by_animation {
        let changed = match (before.get(&id), current.get(&id)) {
            (None, None) => false,
            (Some(Some(i)), Some(Some(j))) => !animations_equal(&mine.animations[*i], &live.animations[*j]),
            _ => true,
        };
        if changed {
            report.stale += parts.len();
            continue;
        }
        report.count += parts.len();
        report.animations.insert(id);
        let Some(&Some(oi)) = theirs.get(&id) else {
            deleted.insert(id);
            continue;
        };
        let incoming = &other.animations[oi];
        let Some(&Some(mi)) = current.get(&id) else {
            added.push(incoming);
            continue;
        };
        let target = &mut live.animations[mi];
        let mut selected = vec![];
        for part in parts {
            match part {
                Part::Animation(_, Section::Properties) => properties(target, incoming),
                Part::Animation(_, section) => {
                    if *section == Section::Whole {
                        properties(target, incoming)
                    }
                    target.events.clone_from(&incoming.events);
                    target.event_groups.clone_from(&incoming.event_groups);
                    report.replaced.insert(id);
                }
                Part::Event(_, event) => selected.push(event),
                Part::Header => unreachable!("headers are checked independently"),
            }
        }
        if !selected.is_empty() {
            report.origins.insert(id, events::apply(target, incoming, &selected));
        }
    }
    if !deleted.is_empty() {
        live.animations.retain(|a| !deleted.contains(&a.id));
    }
    if !added.is_empty() {
        // Preserve the current order, even in a file whose animation IDs are not sorted.
        let mut next = added.into_iter().peekable();
        let old = std::mem::take(&mut live.animations);
        live.animations.reserve(old.len() + next.len());
        for existing in old {
            while let Some(new) = next.next_if(|a| a.id < existing.id) {
                live.animations.push(new.clone());
            }
            live.animations.push(existing);
        }
        live.animations.extend(next.cloned());
    }
    report
}
