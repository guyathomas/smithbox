use super::*;
use sb_contract::AppError;

pub(super) fn add_esd_state(c: &ToolCall) -> ToolResult<Value> {
    change(c, |p, open, view| {
        let at = open.get(c, p)?;
        let (machine, states) = at.machine(c.text("machine"))?;
        let copy = c.value("copyOf").as_i64();
        let original = copy.map(|id| state(machine, states, id)).transpose()?;
        let after = c.value("after").as_i64().or(copy);
        if let Some(id) = after {
            state(machine, states, id)?;
        }
        let id = structure_ops::next_state_id(states);
        let label = if copy.is_some() { "duplicate state" } else { "add state" };
        let reply = json!({"file":at.file.name,"machine":machine_label(machine),"state":id,"copiedFrom":copy});
        bank::edit_named(p, view, at.file.id, label.into(), |edit| {
            let item = match original {
                Some(source) => edit.clone_state(source),
                None => edit.add_state(State::default()),
            };
            edit.insert_state(machine, id, item, after);
            Ok(())
        })
        .map_err(refused)?;
        Ok(reply)
    })
}

fn selected(p: &Project, view: u32, file: u32, machine: i64, state: Option<i64>) -> ToolResult<bool> {
    let shown = EsdViews::of(p, view)?.shown(p)?;
    Ok(shown.is_some_and(|s| {
        s.file.id == file
            && s.machine == machine
            && state.is_none_or(|id| s.selected().is_some_and(|at| at.state_id == id))
    }))
}

pub(super) fn delete_esd_state(c: &ToolCall) -> ToolResult<Value> {
    change(c, |p, open, view| {
        let at = open.get(c, p)?;
        let (machine, states) = at.machine(c.text("machine"))?;
        let id = c.long("state");
        state(machine, states, id)?;
        if id == 0 {
            return Err(ToolError::new("State 0 is where the machine starts; it can't be deleted."));
        }
        let model = at.model;
        let count = checks::transitions_to(model, states, id);
        if count > 0 {
            let leading = states
                .iter()
                .filter(|(k, s)| {
                    **k != id
                        && model
                            .reachable(model[**s].conditions.iter().copied())
                            .iter()
                            .any(|c| model[*c].target == Some(id))
                })
                .map(|(key, _)| key.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            let from = if leading.is_empty() { String::new() } else { format!(", in state(s) {leading}") };
            return Err(ToolError::new(format!("{count} condition(s) lead to state {id}{from}. Change them first.")));
        }
        let clear = selected(p, view, at.file.id, machine, Some(id))?;
        let reply = json!({"file":at.file.name,"machine":machine_label(machine),"deleted":id});
        bank::edit_named(p, view, at.file.id, "delete state".into(), |edit| {
            edit.remove_state(machine, id);
            Ok(())
        })
        .map_err(refused)?;
        if clear {
            EsdViews::select(p, view, None)?;
        }
        Ok(reply)
    })
}

pub(super) fn add_esd_machine(c: &ToolCall) -> ToolResult<Value> {
    change(c, |p, open, view| {
        let at = open.get(c, p)?;
        let source = c.given("copyOf").map(|s| at.machine(s).map(|(id, _)| id)).transpose()?;
        let file = at.file.name.clone();
        let dlse = at.file.is_dlse;
        let words = at.roles.words.clone();
        let label = if source.is_some() { "duplicate machine" } else { "new machine" };
        let inserted = bank::edit_named(p, view, at.file.id, label.into(), |edit| {
            let planned = match source {
                Some(source) => structure_ops::duplicate_machine(edit, source),
                None if dlse => Ok(structure_ops::new_entry_machine(edit)),
                None => structure_ops::new_machine(edit),
            };
            planned.map_err(|e| AppError::refused(words.get(e.key())))
        })
        .map_err(refused)?;
        let (id, _) = inserted.ok_or_else(|| ToolError::new("Smithbox refused the edit."))?;
        Ok(json!({"file":file,"machine":machine_label(id),"copiedFrom":source.map(machine_label)}))
    })
}

pub(super) fn delete_esd_machine(c: &ToolCall) -> ToolResult<Value> {
    change(c, |p, open, view| {
        let at = open.get(c, p)?;
        let (machine, _) = at.machine(c.text("machine"))?;
        let switch = selected(p, view, at.file.id, machine, None)?;
        let first = at
            .model
            .machines()
            .keys()
            .copied()
            .filter(|id| *id != machine)
            .min_by_key(|id| (sub_machine(*id).is_some(), *id));
        let words = at.roles.words.clone();
        let reply = json!({"file":at.file.name,"deleted":machine_label(machine)});
        bank::edit_named(p, view, at.file.id, "delete machine".into(), |edit| {
            structure_ops::delete_machine(edit, machine).map_err(|e| AppError::refused(words.get(e.key())))
        })
        .map_err(refused)?;
        if let Some(first) = first.filter(|_| switch) {
            EsdViews::select_machine(p, view, first)?;
        }
        Ok(reply)
    })
}
