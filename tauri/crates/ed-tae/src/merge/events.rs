//! A timing and a parameter/group change on the same event may be taken separately.
//! All selected edits are applied against the same pair of event lists.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use sb_core::merge::editor::Row;
use sb_core::merge::{MergeChoice, MergeKind};
use sb_scripts::tae::{Animation, Event};

use super::engine::{Part, Review};
use crate::tae_data::{ends_equal, match_events, parameters_equal, EventMatch};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Aspect {
    Whole,
    Timing,
    Content,
}

/// Each incoming event either has a surviving local counterpart or may be inserted.
/// The context is shared by every decision for this animation.
struct Context {
    vanilla_groups: usize,
    mine_match: Vec<bool>,
    mine_of: Vec<Option<usize>>,
    theirs: EventMatch,
}

#[derive(Clone)]
pub(super) struct EventChange {
    aspect: Aspect,
    pub mine: Option<usize>,
    other: Option<usize>,
    context: Arc<Context>,
}

fn timing(a: &Event, b: &Event) -> bool {
    a.start_time == b.start_time && ends_equal(a, b)
}

fn group(event: &Event, animation: &Animation) -> Option<usize> {
    event.group.filter(|&index| index < animation.event_groups.len())
}

fn describe(e: &Event, aspect: Aspect) -> String {
    let end = if e.is_infinite_end() { "∞".into() } else { e.end_time.to_string() };
    match aspect {
        Aspect::Whole => format!("[{}] {} — {end}", e.event_type, e.start_time),
        Aspect::Timing => format!("{} — {end}", e.start_time),
        Aspect::Content => {
            let group = e.group.map_or_else(|| "—".into(), |n| n.to_string());
            let mut bytes = e.parameter_bytes.iter().take(96).map(|byte| format!("{byte:02X}")).collect::<String>();
            if e.parameter_bytes.len() > 96 {
                bytes.push('…')
            }
            format!("u{} · group {group} · {bytes}", e.unk04)
        }
    }
}

fn key(e: &Event) -> (i32, u32, u32, i32, &[u8]) {
    let length = e.parameter_bytes.iter().rposition(|&byte| byte != 0).map_or(0, |i| i + 1);
    (e.event_type, e.start_time.to_bits(), e.stored_end_time().to_bits(), e.unk04, &e.parameter_bytes[..length])
}

fn inverse(pairs: &EventMatch, len: usize) -> Vec<Option<usize>> {
    let mut found = vec![None; len];
    for (i, pair) in pairs.pairs.iter().enumerate() {
        if let Some(pair) = pair {
            found[pair.other] = Some(i)
        }
    }
    found
}

pub(super) fn compare(review: &mut Review, [v, m, o]: [&Animation; 3], theirs: EventMatch) {
    let mine = match_events(&m.events, &v.events);
    let n = v.event_groups.len();
    let context = Arc::new(Context {
        vanilla_groups: n,
        mine_match: mine.pairs.iter().map(Option::is_some).collect(),
        mine_of: inverse(&mine, v.events.len()),
        theirs,
    });
    let incoming = inverse(&context.theirs, v.events.len());
    let animations = [v, m, o];
    let content = |a: &Event, i: usize, b: &Event, j: usize| {
        // Two newly created groups at index n are different objects, even if both are empty.
        let reference =
            |e: &Event, side: usize| group(e, animations[side]).map(|at| (at, if at < n { 0 } else { side }));
        a.unk04 == b.unk04
            && reference(a, i) == reference(b, j)
            && parameters_equal(&a.parameter_bytes, &b.parameter_bytes)
    };
    let policy = review.policy;
    let mut labels = HashMap::<String, usize>::new();
    let mut add = |indexes: [Option<usize>; 3], aspect: Aspect, kind, reason: &str| {
        let sides: [Option<&Event>; 3] = std::array::from_fn(|i| indexes[i].map(|n| &animations[i].events[n]));
        let event = sides[2].or(sides[1]).expect("an event from one of the two sides");
        let suffix = match aspect {
            Aspect::Whole => "",
            Aspect::Timing => " (timing)",
            Aspect::Content => " (content)",
        };
        let mut name =
            format!("{} → {} → event {} @ {}{suffix}", review.name, m.id, event.event_type, event.start_time);
        let occurrence = labels.entry(name.clone()).or_default();
        *occurrence += 1;
        if *occurrence > 1 {
            name.push_str(&format!(" #{}", *occurrence));
        }
        let change = EventChange { aspect, mine: indexes[1], other: indexes[2], context: context.clone() };
        let row =
            Row::new(name, reason, sides.map(|side| side.map(|e| describe(e, aspect))), Part::Event(m.id, change));
        let choice = match kind {
            MergeKind::Conflict => policy.conflicts.choice(),
            MergeKind::Removed if !policy.removals || reason == "Changed_By_Me" => MergeChoice::Mine,
            MergeKind::Added if !policy.additions => MergeChoice::Mine,
            _ => MergeChoice::Theirs,
        };
        review.rows.push((kind, choice, row));
    };
    for (vi, &oi) in incoming.iter().enumerate() {
        let mi = context.mine_of[vi];
        let indexes = [Some(vi), mi, oi];
        let base = &v.events[vi];
        let local = mi.map(|i| &m.events[i]);
        let Some(other) = oi.map(|i| &o.events[i]) else {
            if let Some(local) = local.filter(|_| policy.whole) {
                let keep = !timing(local, base) || !content(local, 1, base, 0);
                add(indexes, Aspect::Whole, MergeKind::Removed, if keep { "Changed_By_Me" } else { "" });
            }
            continue;
        };
        let changed_time = !timing(other, base);
        let changed_content = !content(other, 2, base, 0);
        if !changed_time && !changed_content {
            continue;
        }
        let Some(local) = local else {
            add(indexes, Aspect::Whole, MergeKind::Conflict, "Deleted_Changed");
            continue;
        };
        let mut change = |part, unchanged| {
            if unchanged {
                add(indexes, part, MergeKind::Changed, "")
            } else {
                add(indexes, part, MergeKind::Conflict, "Both_Changed")
            }
        };
        if changed_time && !timing(other, local) {
            change(Aspect::Timing, timing(local, base))
        }
        if changed_content && !content(other, 2, local, 1) {
            change(Aspect::Content, content(local, 1, base, 0))
        }
    }
    let mut local = HashMap::<_, usize>::new();
    for (i, pair) in mine.pairs.iter().enumerate() {
        if pair.is_none() {
            *local.entry(key(&m.events[i])).or_default() += 1
        }
    }
    for (i, pair) in context.theirs.pairs.iter().enumerate() {
        if pair.is_some() {
            continue;
        }
        if let Some(count) = local.get_mut(&key(&o.events[i])).filter(|n| **n > 0) {
            *count -= 1;
            continue;
        }
        add([None, None, Some(i)], Aspect::Whole, MergeKind::Added, "");
    }
}

/// Returns the local event behind each event of the result, to retain editor object identities.
pub(super) fn apply(mine: &mut Animation, other: &Animation, changes: &[&EventChange]) -> Vec<Option<usize>> {
    let context = &changes[0].context;
    let n = context.vanilla_groups;
    let extra: BTreeSet<_> = changes
        .iter()
        .filter(|c| c.aspect != Aspect::Timing)
        .filter_map(|c| group(&other.events[c.other?], other))
        .filter(|&at| at >= n)
        .collect();
    let mut mapped = BTreeMap::new();
    for at in extra {
        mapped.insert(at, mine.event_groups.len());
        mine.event_groups.push(other.event_groups[at].clone());
    }
    let target = |e: &Event| group(e, other).map(|at| if at < n { at } else { mapped[&at] });
    let mut removed = BTreeSet::new();
    let mut insert = BTreeSet::new();
    for change in changes {
        match (change.mine, change.other) {
            (Some(index), None) => {
                removed.insert(index);
            }
            (None, Some(index)) => {
                insert.insert(index);
            }
            (Some(index), Some(incoming)) => {
                let from = &other.events[incoming];
                let to = &mut mine.events[index];
                if change.aspect == Aspect::Timing {
                    to.start_time = from.start_time;
                    to.end_time = from.end_time;
                    to.read_end_time_as_placeholder_value = from.read_end_time_as_placeholder_value;
                } else {
                    to.unk04 = from.unk04;
                    to.parameter_bytes.clone_from(&from.parameter_bytes);
                    to.group = target(from);
                }
            }
            (None, None) => unreachable!("an event change always has a side"),
        }
    }
    // Insert in source order following the nearest surviving counterpart or earlier insertion.
    // My own insertions at that anchor stay first.
    let mut events: Vec<_> = std::mem::take(&mut mine.events)
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !removed.contains(i))
        .map(|(i, e)| (Some(i), e))
        .collect();
    let mut position = 0;
    for (oi, pair) in context.theirs.pairs.iter().enumerate() {
        if let Some(mi) = pair.and_then(|p| context.mine_of[p.other]) {
            if let Some(at) = events.iter().position(|(from, _)| *from == Some(mi)) {
                position = at + 1;
            }
        }
        if !insert.contains(&oi) {
            continue;
        }
        while events.get(position).is_some_and(|(origin, _)| origin.is_some_and(|i| !context.mine_match[i])) {
            position += 1
        }
        let mut event = other.events[oi].clone();
        event.group = target(&event);
        events.insert(position, (None, event));
        position += 1;
    }
    let (origins, data) = events.into_iter().unzip();
    mine.events = data;
    origins
}
