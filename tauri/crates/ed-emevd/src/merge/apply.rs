//! Rebuild the selected parts of a file, keeping local edits to unrelated events and headers.
//! Used by both the interactive editor (which stages these as one reversible edit) and full mods.
use std::collections::{HashMap, HashSet};

use sb_contract::{AppError, Result};
use sb_scripts::emevd::{Emevd, EmevdCatalog, Event};

use super::engine::{Delta, Level, What};
use super::lines;
use crate::emevd_core::{same_body, same_event, same_properties, Layouts};

pub(super) fn current(file: &Emevd, item: &Delta) -> bool {
    let (event, level) = match &item.0 {
        What::Properties { mine, .. } => return same_properties(mine, file),
        What::Event(event, level) => (event, level),
    };
    let mut matching = file.events.iter().filter(|e| e.id == event.id);
    let found = matching.next();
    if matching.next().is_some() {
        return false;
    }
    match (found, event.mine.as_deref()) {
        (None, None) => true,
        (Some(live), Some(mine)) => match level {
            Level::Header => mine.rest_behavior == live.rest_behavior,
            Level::Body | Level::Merged(_) => same_body(mine, live),
            _ => same_event(mine, live),
        },
        _ => false,
    }
}

fn insert(events: &mut Vec<Event>, event: Event, order: &[i64]) {
    let mut preceding = order.iter().take_while(|&&id| id != event.id).collect::<Vec<_>>();
    if preceding.is_empty() {
        events.insert(0, event);
        return;
    }
    while let Some(&id) = preceding.pop() {
        if let Some(index) = events.iter().position(|e| e.id == id) {
            events.insert(index + 1, event);
            return;
        }
    }
    events.push(event);
}

#[derive(Default)]
pub(super) struct Report {
    pub applied: usize,
    pub warnings: Vec<String>,
}

pub(super) fn apply(
    file: &mut Emevd,
    catalog: &EmevdCatalog,
    order: &[i64],
    selected: Vec<Delta>,
    ids: &HashMap<i64, i64>,
) -> Result<Report> {
    let mut report = Report::default();
    let mut work = vec![];
    let mut hunks = HashSet::new();
    for delta in selected {
        if let What::Event(event, Level::Lines(index)) = &delta.0 {
            hunks.insert((event.id, *index));
            continue;
        }
        if current(file, &delta) {
            work.push(delta.0);
        } else {
            let name = delta.event().map_or_else(|| "Properties".into(), |e| e.id.to_string());
            report.warnings.push(format!("Stale: {name}"));
        }
    }
    work.sort_by_key(|what| match what {
        What::Properties { .. } => 0,
        What::Event(event, _) if event.other.is_none() => 1,
        What::Event(event, Level::Whole) if event.mine.is_some() => 3,
        What::Event(_, Level::Whole) => 4,
        _ => 2,
    });
    let layouts = Layouts::new(catalog, file.big_endian());
    for change in work {
        let (event, level) = match change {
            What::Properties { other, .. } => {
                file.linked_file_offsets.clone_from(&other.linked_file_offsets);
                file.string_data.clone_from(&other.string_data);
                report.applied += 1;
                continue;
            }
            What::Event(event, level) => (event, level),
        };
        let index = file.events.iter().position(|e| e.id == event.id);
        let Some(incoming) = &event.other else {
            if let Some(index) = index {
                file.events.remove(index);
                report.applied += 1;
            }
            continue;
        };
        if matches!(level, Level::Whole) {
            let mut copy = (**incoming).clone();
            lines::retarget(layouts, &mut copy, ids).map_err(AppError::invalid)?;
            if let Some(&new_id) = ids.get(&event.id) {
                let Some(index) = index.filter(|_| !file.events.iter().any(|e| e.id == new_id)) else {
                    return Err(AppError::refused(format!("The event can no longer be added as {new_id}")));
                };
                copy.id = new_id;
                file.events.insert(index + 1, copy);
            } else if let Some(index) = index {
                file.events[index] = copy;
            } else {
                insert(&mut file.events, copy, order);
            }
        } else {
            let index = index.ok_or_else(|| AppError::refused("Event no longer present"))?;
            let live = &mut file.events[index];
            match level {
                Level::Header => live.rest_behavior = incoming.rest_behavior,
                Level::Body => {
                    let mut copy = (**incoming).clone();
                    lines::retarget(layouts, &mut copy, ids).map_err(AppError::invalid)?;
                    live.instructions = copy.instructions;
                    live.parameters = copy.parameters;
                    live.empty_parameters_offset = copy.empty_parameters_offset;
                }
                Level::Merged(lines) => match lines.build(layouts, |h| hunks.contains(&(event.id, h)), ids) {
                    Ok((merged, warnings)) => {
                        live.instructions = merged.instructions;
                        live.parameters = merged.parameters;
                        report.warnings.extend(warnings.into_iter().map(|w| format!("{}: {w}", event.id)));
                    }
                    Err(problem) => {
                        report.warnings.push(format!("{}: {problem}", event.id));
                        continue;
                    }
                },
                Level::Whole | Level::Lines(_) => unreachable!(),
            }
        }
        report.applied += 1;
    }
    Ok(report)
}
