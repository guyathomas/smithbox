use super::*;

pub(super) fn set_lua_script(c: &ToolCall) -> ToolResult<Value> {
    commit(c, |_, _| {
        let text = c.given("text").ok_or_else(|| ToolError::new("The new text is required."))?;
        Ok((text.replace("\r\n", "\n"), None))
    })
}

pub(super) fn replace_lua_text(c: &ToolCall) -> ToolResult<Value> {
    commit(c, |target, body| {
        let find = c.text("find").replace("\r\n", "\n");
        if find.is_empty() {
            return Err(ToolError::new("find is required."));
        }
        let count = body.matches(&find).count();
        if count == 0 {
            return Err(ToolError::new(format!("The text to replace was not found in {}. Check it with get_lua_script (case and whitespace must match).",target.entry)));
        }
        if count > 1 && c.flag("all") != Some(true) {
            return Err(ToolError::new(format!(
                "The text occurs {count} times in {}. Give more surrounding text, or set all.",
                target.entry
            )));
        }
        let replace = c.text("replace").replace("\r\n", "\n");
        let text = super::super::replace(body, &find, &replace, count)?;
        Ok((text, Some(count)))
    })
}

fn commit(c: &ToolCall, make: impl FnOnce(&Target, &str) -> ToolResult<(String, Option<usize>)>) -> ToolResult<Value> {
    c.require_edits()?;
    let target = Target::required(c)?;
    let before = target.load(c)?;
    let (text, replaced) = make(&target, before.as_str())?;
    let result = change_at(c, target.project, |p| {
        let now = bank(p)?.script(target.id)?;
        if !now.text().is_some_and(|current| Arc::ptr_eq(current, &before)) {
            return Err(ToolError::new("The Lua script changed. Read it again before editing."));
        }
        if !editor::set_text(p, target.id, text).map_err(refused)? {
            return Ok(None);
        }
        let changed = bank(p)?.script(target.id)?;
        Ok(Some((changed.text().expect("the edit installed text").clone(), changed.is_incomplete)))
    })?;
    let Some((text, incomplete)) = result else {
        return Ok(json!({"changed":false,"message":"The script already has this text."}));
    };
    let words = c.host().shared.get::<Localization>();
    let problems = text
        .parse()
        .problems
        .iter()
        .map(|p| format!("line {}, column {}: {}", p.line, p.column, editor::syntax_message(&words, &p.message)))
        .collect::<Vec<_>>();
    Ok(json!({
        "file":target.file,"entry":target.entry,"changed":true,"replaced":replaced,
        "syntaxProblems":(!problems.is_empty()).then_some(problems),"saveProblem":text.save_problem(&words,incomplete)
    }))
}

pub(super) fn select_lua_script(c: &ToolCall) -> ToolResult<Value> {
    let target = Target::required(c)?;
    let line = c.integer("line");
    c.navigate(|p| {
        current(p, target.project)?;
        if line > 0 {
            LuaView::show_line(p, target.id, line as usize)?
        } else {
            LuaView::select_script(p, target.id)?
        }
        Ok(json!({"selected":target.key(),"line":(line>0).then_some(line),"note":"Shown in the Lua Editor."}))
    })
}

pub(super) fn undo(c: &ToolCall) -> ToolResult<String> {
    c.require_edits()?;
    let requested = if let Some(script) = c.trimmed("script") {
        let mut parts = script.split(['/', '|']);
        let file = File::open(c, parts.next().unwrap_or_default())?;
        Some(file.script(c, parts.next())?)
    } else {
        None
    };
    c.edit(|p|{
        if let Some(target)=&requested { current(p,target.project)?; }
        p.take_back()?;
        let bank=bank(p)?;
        let target=match requested{
            Some(target)=>{
                bank.script(target.id)?;
                target
            }
            None=>{
                let script=p.parts.get::<LuaView>()?.shown(bank).ok_or_else(||ToolError::new(
                    "No Lua script is selected. Pass the script as 'binder/entry' (e.g. 430000_battle/430000_battle.lua)."
                ))?;
                Target::new(p,bank.container(script.container)?,script)
            }
        };
        if p.undo_independent(HISTORY,target.id).map_err(refused)?.is_none(){
            return Err(ToolError::new(format!("There is nothing to undo in {}.",target.key())))
        }
        Ok(format!("Lua edit of {}",target.key()))
    })
}
