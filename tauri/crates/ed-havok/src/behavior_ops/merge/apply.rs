//! Stage all accepted changes as a single reversible edit. Event and variable removal comes first
//! because it moves existing references. States reserve their IDs before any transitions arrive.
use std::collections::{HashMap, HashSet};

use sb_contract::{AppError, Description, Result};
use serde::Serialize;
use ts_rs::TS;

use crate::behavior_core::{Behavior, Symbols};
use crate::behavior_ops::{BehaviorEdit, Context, Operation};
use crate::doc_model::{gone, HavokAction, HavokDoc, IndexRole, Place};

use super::import::{Added, Imports};
use super::index::{entries, Entry};
use super::plan::{Action, Change, Choices, Owner, Plan};

#[derive(Debug, Default, Serialize, TS)]
pub(super) struct BehaviorMergeResult {
    pub applied: usize,
    pub problems: Vec<String>,
    pub notes: Vec<String>,
}

pub(super) fn apply(
    context: Context,
    doc: &HavokDoc,
    character: Option<&HavokDoc>,
    plan: &Plan,
    choices: &Choices,
) -> Result<(Option<HavokAction>, BehaviorMergeResult)> {
    let mut selected = choices.selected(plan)?;
    selected.sort_by_key(|change| match change.action {
        Action::DeleteEvent => 0,
        Action::DeleteVariable => 1,
        Action::AddEvent => 2,
        Action::AddVariable(_) | Action::Retype(_) => 3,
        Action::Insert { state: true, .. } => 4,
        Action::Insert { .. } => 5,
        Action::Field { .. } => 6,
        Action::Remove { .. } => 7,
        Action::Reorder { .. } => 8,
    });
    let mut imports = Imports::new(plan);
    let mut result = BehaviorMergeResult::default();
    let symbols = Symbols::of(doc).ok_or_else(gone)?;
    reserve(Behavior::new(doc.document(), &symbols), &selected, &mut imports, &mut result)?;
    let title = Description::new(context.words.format("HAVOK_Merge_Header", &[]));
    let mut edit = BehaviorEdit::with(context, doc, character)?;
    for change in selected {
        match stage(&mut edit, &imports, change) {
            Ok(added) => {
                imports.copies.extend(added.copies);
                if added.dropped > 0 {
                    result.notes.push(format!(
                        "{} · {} omitted {} bindings to missing variables.",
                        change.owner.text(),
                        change.path,
                        added.dropped
                    ));
                }
                result.applied += 1;
            }
            Err(e) => {
                let problem = format!("{} · {} · {e}", change.owner.text(), change.path);
                // Other state entries may already contain forward references to this reserved ID.
                // In that case none of the staged operations can be committed safely.
                if matches!(change.action, Action::Insert { state: true, .. }) {
                    return Err(AppError::refused(problem));
                }
                result.problems.push(problem);
            }
        }
    }
    let action = edit.finish(title)?;
    if action.is_none() {
        result.applied = 0;
    }
    Ok((action, result))
}

fn reserve(file: Behavior, changes: &[&Change], imports: &mut Imports, result: &mut BehaviorMergeResult) -> Result<()> {
    let mut used: HashMap<&Place, HashSet<i32>> = HashMap::new();
    let other = imports.incoming;
    for change in changes {
        let (Owner::Object(machine, _), Action::Insert { source, state: true, .. }) = (&change.owner, &change.action)
        else {
            continue;
        };
        let state = source.target(other.document).ok_or_else(gone)?;
        let id = other.int(&state, "stateId");
        let name = other.text(&state, "name");
        let ids = used.entry(machine).or_insert_with(|| file.state_names(machine).map(|(n, _)| n).collect());
        let new = if ids.contains(&id) {
            let new = ids
                .iter()
                .max()
                .copied()
                .unwrap_or(-1)
                .checked_add(1)
                .ok_or_else(|| AppError::refused("No free state ID after the highest one."))?;
            result.notes.push(format!("Renumbered {name} in {} from {id} to {new}.", file.label(machine)));
            new
        } else {
            id
        };
        ids.insert(new);
        imports.ids.insert(state, new);
    }
    Ok(())
}

fn stage(edit: &mut BehaviorEdit, imports: &Imports, change: &Change) -> Result<Added> {
    match (&change.action, &change.owner) {
        (Action::DeleteEvent, Owner::Event(name)) => edit.run(|op| {
            let names = op.behavior.names(IndexRole::Event).unwrap_or_default();
            let events =
                names.iter().enumerate().filter_map(|(i, n)| (n == &**name).then_some(i as i32)).collect::<Vec<_>>();
            op.delete_events(&events)
        })?,
        (Action::DeleteVariable, Owner::Variable(name)) => edit.run(|op| {
            let i = op.behavior.find_variable(name).ok_or_else(gone)?;
            op.delete_variable(i)
        })?,
        (Action::AddEvent, Owner::Event(name)) => edit.run(|op| op.add_event(name).map(drop))?,
        (Action::Retype(i), Owner::Variable(name)) => return edit.run(|op| imports.retype(op, name, *i)),
        (Action::AddVariable(i), Owner::Variable(_)) => {
            let variable = imports.incoming.snapshot_variable(*i).ok_or_else(gone)?;
            edit.run(|op| op.paste_variable(&variable).map(drop))?;
        }
        (Action::Insert { source, list, order, at, append, .. }, _) => {
            let list = edit.now(list).ok_or_else(gone)?;
            return edit.run(|op| {
                let keys = current_keys(op, &list)?;
                if keys.contains(&order[*at]) {
                    return Ok(Added::default());
                }
                let pos = if *append {
                    keys.len()
                } else {
                    let positions: HashMap<_, _> = keys.iter().enumerate().map(|(i, k)| (k, i + 1)).collect();
                    order[..*at].iter().rev().find_map(|k| positions.get(k).copied()).unwrap_or(0)
                };
                let (entry, added) = imports.import(op, source)?;
                op.draft.insert(&list, pos, entry)?;
                Ok(added)
            });
        }
        (Action::Field { source, destination }, _) => {
            let destination = edit.now(destination).ok_or_else(gone)?;
            return edit.run(|op| imports.field(op, source, &destination));
        }
        (Action::Remove { item }, _) => {
            if let Some(item) = edit.now(item) {
                edit.run(|op| op.draft.remove_item(&item).map(drop))?;
            }
        }
        (Action::Reorder { list, order }, _) => {
            let list = edit.now(list).ok_or_else(gone)?;
            edit.run(|op| reorder(op, &list, order))?;
        }
        _ => return Err(gone()),
    }
    Ok(Added::default())
}

fn current_keys(op: &Operation, list: &Place) -> Result<Vec<Entry>> {
    let owner = list.split_last().ok_or_else(gone)?.0;
    let machine = op.behavior.owning_state_machine(&owner);
    entries(op.behavior, list, machine.as_ref())
        .ok_or_else(|| AppError::refused("The list can no longer be matched by key."))
}

fn reorder(op: &mut Operation, list: &Place, order: &[Entry]) -> Result<()> {
    let keys = current_keys(op, list)?;
    let positions: HashMap<_, _> = keys.iter().enumerate().map(|(i, k)| (k, i)).collect();
    let from: Vec<_> = order.iter().filter_map(|key| positions.get(key).copied()).collect();
    let mut to = from.clone();
    to.sort_unstable();
    for (src, dest) in from.into_iter().zip(to).filter(|(src, dest)| src != dest) {
        let value = list.item(src).value(op.behavior.document).ok_or_else(gone)?;
        op.draft.set_item(list, dest, value)?;
    }
    Ok(())
}
