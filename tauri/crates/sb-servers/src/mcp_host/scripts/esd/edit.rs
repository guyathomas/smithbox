use super::*;

fn condition(at: &At, state: StateId, path: &str) -> ToolResult<ConditionId> {
    let path = path.trim();
    if path.is_empty() {
        return Err(ToolError::new("A condition path is required (e.g. '0' or '0.1')."));
    }
    let mut list = &at.model[state].conditions;
    let mut selected = None;
    for part in path.split('.') {
        let id = part.trim().parse::<usize>().ok().and_then(|i| list.get(i)).ok_or_else(|| {
            ToolError::new(format!(
                "Condition path '{path}' doesn't exist in this state. Use get_esd to see the paths."
            ))
        })?;
        selected = Some(*id);
        list = &at.model[*id].subconditions;
    }
    selected.ok_or_else(|| ToolError::new("A condition path is required."))
}

fn compile(at: &At, old: &[u8], text: &str, what: &str) -> ToolResult<Vec<u8>> {
    expr_text::recompile(old, text, at.roles.catalog, None).map_err(|e| {
        ToolError::new(format!("{what} doesn't compile: {} (at character {}).", at.roles.words.get(e.key), e.position))
    })
}

fn target(id: Option<i64>) -> String {
    id.map_or_else(|| "none".to_owned(), |id| id.to_string())
}

pub(super) fn set_esd_condition(c: &ToolCall) -> ToolResult<Value> {
    change(c, |p, open, view| {
        let at = open.get(c, p)?;
        let (machine, states) = at.machine(c.text("machine"))?;
        let key = c.long("state");
        let state_id = state(machine, states, key)?;
        let path = c.text("condition");
        let id = condition(&at, state_id, path)?;
        let original = &at.model[id];
        if c.given("test").is_none() && c.given("target").is_none() {
            return Err(ToolError::new("Nothing to change: pass test and/or target."));
        }
        let mut changes = Vec::new();
        let mut test = None;
        if let Some(text) = c.given("test") {
            let bytes = compile(&at, &original.evaluator, text, "The test")?;
            if bytes != original.evaluator {
                let cat = at.roles.catalog;
                changes.push(
                    json!({"field":"test","from":expression(cat,&original.evaluator),"to":expression(cat,&bytes)}),
                );
                test = Some(bytes);
            }
        }
        let mut next = original.target;
        if let Some(text) = c.given("target") {
            next = if text.trim().eq_ignore_ascii_case("none") {
                None
            } else {
                let id =
                    text.trim().parse::<i64>().map_err(|_| ToolError::new("target must be a state ID or 'none'."))?;
                state(machine, states, id)?;
                Some(id)
            };
            if next != original.target {
                changes.push(json!({"field":"target","from":target(original.target),"to":target(next)}));
            }
        }
        if changes.is_empty() {
            return Ok(json!({"changed":0,"message":"The condition already has these values."}));
        }
        let shared = at.model.reference_counts(states).get(&id).copied().filter(|count| *count > 1);
        let reply = json!({"file":at.container.name,"machine":machine_label(machine),"state":key,"condition":path,"changed":changes.len(),"changes":changes,"sharedBy":shared});
        bank::edit_named(p, view, at.file.id, "MCP condition edit".into(), |edit| {
            let updated = edit.condition_mut(id);
            if let Some(bytes) = test {
                updated.evaluator = bytes;
            }
            updated.target = next;
            Ok(())
        })
        .map_err(refused)?;
        Ok(reply)
    })
}

pub(super) fn set_esd_command_args(c: &ToolCall) -> ToolResult<Value> {
    change(c, |p, open, view| {
        let at = open.get(c, p)?;
        let (machine, states) = at.machine(c.text("machine"))?;
        let key = c.long("state");
        let state_id = state(machine, states, key)?;
        let state = &at.model[state_id];
        let commands = match c.text("list").trim().to_ascii_lowercase().as_str() {
            "entry" => &state.entry,
            "exit" => &state.exit,
            "while" => &state.during,
            "pass" => {
                let path = c.given("condition").ok_or_else(|| ToolError::new("'pass' needs the condition path."))?;
                &at.model[condition(&at, state_id, path)?].pass
            }
            _ => return Err(ToolError::new("list must be 'entry', 'exit', 'while' or 'pass'.")),
        };
        let id = *commands.get(c.integer("command") as usize).ok_or_else(|| {
            ToolError::new(format!(
                "That list has {} commands; command must be 0 to {}.",
                commands.len(),
                commands.len() as i64 - 1
            ))
        })?;
        let command = &at.model[id];
        let args =
            c.value("args").as_object().filter(|a| !a.is_empty()).ok_or_else(|| ToolError::new("No args given."))?;
        let mut changed = Vec::new();
        let mut changes = Vec::new();
        let mut positions = std::collections::HashSet::new();
        for (key, text) in args {
            let i = key.trim().parse::<usize>().ok().filter(|i| *i < command.args.len()).ok_or_else(|| {
                ToolError::new(format!("Arg '{key}' must be a position from 0 to {}.", command.args.len() as i64 - 1))
            })?;
            if !positions.insert(i) {
                return Err(ToolError::new(format!("Arg {i} was supplied twice.")));
            }
            let old = &command.args[i];
            let bytes = compile(&at, old, text.as_str().unwrap_or_default(), &format!("Arg {i}"))?;
            if bytes != *old {
                let cat = at.roles.catalog;
                changes.push(json!({"arg":i,"from":expression(cat,old),"to":expression(cat,&bytes)}));
                changed.push((i, bytes));
            }
        }
        if changes.is_empty() {
            return Ok(json!({"changed":0,"message":"The args already have these values."}));
        }
        let reply = json!({"file":at.container.name,"machine":machine_label(machine),"state":key,"command":at.roles.command_name(command),"changed":changes.len(),"changes":changes});
        bank::edit_named(p, view, at.file.id, "MCP command edit".into(), |edit| {
            let command = edit.command_mut(id);
            for (i, bytes) in changed {
                command.args[i] = bytes;
            }
            Ok(())
        })
        .map_err(refused)?;
        Ok(reply)
    })
}
