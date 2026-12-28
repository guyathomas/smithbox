//! File properties, whole events, rest behavior, and bodies are independent decisions. When both
//! sides edited the same body, give each overlapping set of lines a separate decision.
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use indexmap::IndexMap;
use sb_contract::{AppError, Result};
use sb_core::merge::editor::{Difference, Policy, Row};
use sb_core::merge::{MergeChoice, MergeKind};
use sb_scripts::emevd::{Emevd, EmevdCatalog, Event};

use super::lines::Lines;
use crate::emevd_core::{same_body, same_event, same_properties, Layouts, Script};

#[derive(Clone)]
pub(super) enum Level {
    Whole,
    Header,
    Body,
    Merged(Arc<Lines>),
    Lines(usize),
}

pub(super) struct EventDelta {
    pub id: i64,
    pub mine: Option<Arc<Event>>,
    pub other: Option<Arc<Event>>,
    pub calls: Vec<i64>,
}

#[derive(Clone)]
pub(crate) struct Delta(pub(super) What);

#[derive(Clone)]
pub(super) enum What {
    Properties { mine: Arc<Emevd>, other: Arc<Emevd> },
    Event(Arc<EventDelta>, Level),
}

impl Delta {
    pub(super) fn event(&self) -> Option<&EventDelta> {
        match &self.0 {
            What::Properties { .. } => None,
            What::Event(event, _) => Some(event),
        }
    }

    pub(super) fn dependency(&self) -> Option<i64> {
        match &self.0 {
            What::Event(event, Level::Whole) if event.other.is_some() => Some(event.id),
            _ => None,
        }
    }

    pub(super) fn calls(&self) -> &[i64] {
        match &self.0 {
            What::Event(event, Level::Whole | Level::Body | Level::Merged(_)) => &event.calls,
            _ => &[],
        }
    }
}

pub(super) struct Compared {
    pub order: Vec<i64>,
    pub items: Vec<Difference<Delta>>,
    pub warnings: Vec<String>,
}

fn index(
    file: &Emevd,
    side: &str,
    duplicates: &mut HashSet<i64>,
    warnings: &mut Vec<String>,
) -> IndexMap<i64, Arc<Event>> {
    let mut events = IndexMap::new();
    for event in &file.events {
        if events.insert(event.id, Arc::new(event.clone())).is_some() && duplicates.insert(event.id) {
            warnings.push(format!("Duplicate_Event: {} ({side})", event.id));
        }
    }
    events
}

fn properties(file: &Emevd) -> String {
    format!("{} links · {} string bytes", file.linked_file_offsets.len(), file.string_data.len())
}

fn head(file: &Emevd) -> Arc<Emevd> {
    Arc::new(Emevd {
        format: file.format,
        events: vec![],
        linked_file_offsets: file.linked_file_offsets.clone(),
        string_data: file.string_data.clone(),
    })
}

fn describe(event: &Event) -> String {
    format!("{:?} · {} lines · {} parameters", event.rest_behavior, event.instructions.len(), event.parameters.len())
}

fn excerpt(event: &Event, range: Range<usize>) -> String {
    use std::fmt::Write;
    let count = range.len();
    let mut result = String::new();
    for line in range.take(8) {
        let instr = &event.instructions[line];
        let _ = write!(result, "{}  {}[{}] ", line + 1, instr.bank, instr.id);
        for byte in instr.arg_data.iter().take(32) {
            let _ = write!(result, "{byte:02X}");
        }
        if instr.arg_data.len() > 32 {
            result.push('…');
        }
        if let Some(layer) = instr.layer {
            let _ = write!(result, " ({layer})");
        }
        result.push('\n');
    }
    if count > 8 {
        result.push('…');
    }
    if count == 0 {
        result.push('—');
    }
    result
}

struct Compare<'a> {
    layouts: Layouts<'a>,
    policy: Policy,
    merge_lines: bool,
    output: Compared,
}

impl Compare<'_> {
    fn whole(&mut self, base: Option<&Event>, event: Arc<EventDelta>) {
        let mine = event.mine.as_deref();
        let other = event.other.as_deref();
        let Some((kind, choice)) = self.policy.classify(base, mine, other, same_event) else { return };
        let values = [base, mine, other].map(|event| event.map(describe));
        let both_added = mine.is_some() && other.is_some() && base.is_none();
        let reason = if both_added {
            "Both_Added"
        } else if kind == MergeKind::Conflict {
            "Deleted_Changed"
        } else if kind == MergeKind::Removed && mine.zip(base).is_some_and(|(m, v)| !same_event(m, v)) {
            "Changed_By_Me"
        } else {
            values[2].as_deref().or(values[1].as_deref()).unwrap_or_default()
        }
        .to_owned();
        let mut row = Row::new(event.id.to_string(), reason, values, Delta(What::Event(event, Level::Whole)));
        if both_added {
            row = row.takes_new_id();
        }
        self.output.items.push((kind, choice, row));
    }

    fn compare(&mut self, base: Option<Arc<Event>>, mine: Option<Arc<Event>>, other: Option<Arc<Event>>, id: i64) {
        if mine.as_deref().zip(other.as_deref()).is_some_and(|(m, o)| same_event(m, o)) {
            return;
        }
        let calls = other
            .as_deref()
            .map(|event| {
                let mut seen = HashSet::new();
                Script::new(self.layouts, event)
                    .lines
                    .iter()
                    .filter_map(|line| line.starts())
                    .filter(|id| seen.insert(*id))
                    .collect()
            })
            .unwrap_or_default();
        let event = Arc::new(EventDelta { id, mine, other, calls });
        let (Some(v), Some(m), Some(o)) = (&base, &event.mine, &event.other) else {
            self.whole(base.as_deref(), event);
            return;
        };
        let subjects = [v, m, o];
        let [vr, mr, or] = subjects.map(|event| &event.rest_behavior);
        if let Some((kind, choice)) = self.policy.classify(Some(vr), Some(mr), Some(or), PartialEq::eq) {
            let values = subjects.map(|file| Some(format!("{:?}", file.rest_behavior)));
            let delta = Delta(What::Event(event.clone(), Level::Header));
            let row = Row::new(format!("{id} → rest"), format!("{mr:?} → {or:?}"), values, delta);
            self.output.items.push((kind, choice, row));
        }
        let Some((kind, choice)) = self.policy.classify(Some(&**v), Some(&**m), Some(&**o), same_body) else { return };
        let mut reason = if kind == MergeKind::Changed { "" } else { "Both_Changed" };
        if kind == MergeKind::Conflict && self.merge_lines {
            match Lines::merge(self.layouts, v.clone(), m.clone(), o.clone()) {
                Ok(lines) => {
                    self.merged(v, &event, lines);
                    return;
                }
                Err(problem) => reason = problem,
            }
        }
        let values = subjects.map(|event| Some(excerpt(event, 0..event.instructions.len())));
        let detail = if reason.is_empty() { describe(o) } else { reason.to_owned() };
        self.output.items.push((
            kind,
            choice,
            Row::new(format!("{id} → body"), detail, values, Delta(What::Event(event, Level::Body))),
        ));
    }

    fn merged(&mut self, base: &Event, event: &Arc<EventDelta>, lines: Lines) {
        let (Some(mine), Some(other)) = (event.mine.as_ref(), event.other.as_ref()) else { return };
        if lines.hunks.is_empty()
            && lines.build(self.layouts, |_| false, &HashMap::new()).is_ok_and(|(new, _)| same_body(mine, &new))
        {
            return;
        }
        let lines = Arc::new(lines);
        let id = event.id;
        let files = [base, &**mine, &**other];
        let values = files.map(|file| Some(describe(file)));
        let detail = format!(
            "{} → {} lines · {} conflicts",
            mine.instructions.len(),
            other.instructions.len(),
            lines.hunks.len()
        );
        self.output.warnings.extend(lines.warnings.iter().map(|warning| format!("{id}: {warning}")));
        let delta = Delta(What::Event(event.clone(), Level::Merged(lines.clone())));
        self.output.items.push((
            MergeKind::Changed,
            MergeChoice::Theirs,
            Row::new(format!("{id} → merge lines"), detail, values, delta),
        ));
        for (index, hunk) in lines.hunks.iter().enumerate() {
            let values = std::array::from_fn(|i| Some(excerpt(files[i], hunk.0[i].clone())));
            let detail = values[2].as_deref().unwrap_or_default().lines().next().unwrap_or_default().to_owned();
            let delta = Delta(What::Event(event.clone(), Level::Lines(index)));
            let name = format!("{id} → lines #{}", index + 1);
            self.output.items.push((
                MergeKind::Conflict,
                self.policy.conflicts.choice(),
                Row::new(name, detail, values, delta),
            ));
        }
    }
}

pub(super) fn compare(
    base: Option<&Emevd>,
    mine: &Emevd,
    other: &Emevd,
    catalog: &EmevdCatalog,
    policy: Policy,
    merge_lines: bool,
) -> Result<Compared> {
    if mine.format != other.format {
        return Err(AppError::invalid(format!("EMEVD formats differ: {:?} / {:?}", mine.format, other.format)));
    }
    let mut output = Compared { order: vec![], items: vec![], warnings: vec![] };
    let base = base.filter(|file| {
        if file.format != mine.format {
            output.warnings.push("Vanilla_Unreadable".into());
            return false;
        }
        true
    });
    if let Some((kind, choice)) = policy.classify(base, Some(mine), Some(other), same_properties) {
        let values = [base, Some(mine), Some(other)].map(|file| file.map(properties));
        let delta = Delta(What::Properties { mine: head(mine), other: head(other) });
        output.items.push((kind, choice, Row::new("Properties", properties(other), values, delta)));
    }
    let mut duplicates = HashSet::new();
    let mut make = |file, side| index(file, side, &mut duplicates, &mut output.warnings);
    let vanilla = base.map(|file| make(file, "vanilla")).unwrap_or_default();
    let ours = make(mine, "mine");
    let theirs = make(other, "theirs");
    // No side of a duplicate event ID uniquely identifies an event. In particular an unreadable
    // incoming duplicate must not be mistaken for deletion.
    output.order.extend(theirs.keys().filter(|id| !duplicates.contains(id)).copied());
    let mut work = Compare { layouts: Layouts::new(catalog, mine.big_endian()), policy, merge_lines, output };
    for (&id, event) in &theirs {
        if !duplicates.contains(&id) {
            work.compare(vanilla.get(&id).cloned(), ours.get(&id).cloned(), Some(event.clone()), id);
        }
    }
    if policy.whole {
        for (&id, event) in &vanilla {
            if !duplicates.contains(&id) && !theirs.contains_key(&id) && ours.contains_key(&id) {
                work.compare(Some(event.clone()), ours.get(&id).cloned(), None, id);
            }
        }
    }
    Ok(work.output)
}
