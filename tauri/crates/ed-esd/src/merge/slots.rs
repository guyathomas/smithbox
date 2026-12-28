//! Optional talk-list fix. Move only newly imported options sharing a slot with a local one.
//! Preserve local condition graphs and rewrite only integer equality tests on the result function.
use std::collections::{HashMap, HashSet};

use crate::esd_core::catalog::KindCatalog;
use crate::esd_core::expr::{set_literal, Expr, Literal};
use crate::esd_core::{CommandId, CommandKind, ConditionId, Editing, EsdModel, State, StateId};

fn slot(model: &EsdModel, id: CommandId, catalog: &KindCatalog) -> Option<(usize, i64)> {
    let command = &model[id];
    if command.kind() != CommandKind::Game {
        return None;
    }
    let def = catalog.command(command.bank, command.id)?;
    def.name.as_ref().filter(|name| name.starts_with("AddTalkListData"))?;
    let index = def.args.iter().position(|arg| arg.name.as_deref() == Some("slot"))?;
    let value = Expr::decode(command.args.get(index)?)?.constant()?;
    Some((index, value))
}

fn tests(code: &[u8], map: &HashMap<i64, i32>, function: i32) -> Option<Vec<u8>> {
    let root = Expr::decode(code)?;
    let mut result = None;
    for (node, path) in root.literals() {
        let Expr::Int { value, .. } = node else { continue };
        let Some(&new) = map.get(&i64::from(*value)) else { continue };
        let Some((&which, parent)) = path.split_last() else { continue };
        let Some(Expr::Binary { op: 0x95, sides }) = root.at(parent) else { continue };
        let call = sides[1 - which].strip();
        if call.function_id() == Some(function) && call.call_args().is_empty() {
            result = Some(set_literal(result.as_deref().unwrap_or(code), &path, Literal::Int(new.into()))?);
        }
    }
    result
}

fn rewrite(edit: &mut Editing, built: &mut State, mine: &HashSet<ConditionId>, map: &HashMap<i64, i32>, function: i32) {
    // Work upwards from the changed nodes. Shared subconditions and cycles must stay shared.
    let mut parents = HashMap::<ConditionId, Vec<ConditionId>>::new();
    let mut changed = HashMap::new();
    for id in edit.reachable(built.conditions.iter().copied()) {
        if mine.contains(&id) {
            continue;
        }
        for &child in &edit[id].subconditions {
            parents.entry(child).or_default().push(id);
        }
        if let Some(code) = tests(&edit[id].evaluator, map, function) {
            changed.insert(id, code);
        }
    }
    let mut pending: Vec<_> = changed.keys().copied().collect();
    let mut copies = HashMap::new();
    while let Some(id) = pending.pop() {
        if copies.contains_key(&id) {
            continue;
        }
        let mut condition = edit[id].clone();
        if let Some(code) = changed.remove(&id) {
            condition.evaluator = code
        }
        copies.insert(id, edit.add_condition(condition));
        pending.extend(parents.remove(&id).unwrap_or_default());
    }
    let replace = |list: &mut [ConditionId]| {
        for id in list {
            if let Some(new) = copies.get(id) {
                *id = *new;
            }
        }
    };
    for &id in copies.values() {
        replace(&mut edit.condition_mut(id).subconditions);
    }
    replace(&mut built.conditions);
}

pub(super) fn fix(edit: &mut Editing, built: &mut State, mine: StateId, catalog: &KindCatalog) {
    let owned: HashSet<_> = edit[mine].commands().collect();
    let slots: HashSet<_> = built.commands().filter_map(|id| slot(edit, id, catalog).map(|(_, n)| n)).collect();
    let mut next = slots.iter().max().copied().unwrap_or(-1);
    let occupied: HashSet<_> = built
        .commands()
        .filter(|id| owned.contains(id))
        .filter_map(|id| slot(edit, id, catalog).map(|(_, n)| n))
        .collect();
    let mut mapping = HashMap::new();
    for list in [&mut built.entry, &mut built.during, &mut built.exit] {
        for id in list {
            if owned.contains(id) {
                continue;
            }
            let Some((arg, old)) = slot(edit, *id, catalog) else { continue };
            if !occupied.contains(&old) {
                continue;
            }
            let new = match mapping.get(&old) {
                Some(&new) => new,
                None => {
                    let Ok(new) = i32::try_from(next.saturating_add(1)) else { continue };
                    next = new.into();
                    mapping.insert(old, new);
                    new
                }
            };
            let mut command = edit[*id].clone();
            command.args[arg] = Expr::int(new).encode();
            *id = edit.add_command(command);
        }
    }
    let Some((&function, _)) =
        catalog.functions.iter().find(|(_, def)| def.name.as_deref() == Some("GetTalkListEntryResult"))
    else {
        return;
    };
    if !mapping.is_empty() {
        let conditions = edit.reachable(edit[mine].conditions.iter().copied()).into_iter().collect();
        rewrite(edit, built, &conditions, &mapping, function);
    }
}
