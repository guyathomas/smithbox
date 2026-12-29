use super::core::EditEvents;
use super::*;

pub(super) fn commit(
    c: &ToolCall,
    copy: bool,
    build: impl FnOnce(&Project, &Opened, &Opened) -> ToolResult<(Option<EditEvents>, Value)>,
) -> ToolResult<Value> {
    c.require_edits()?;
    let open = File::required(c)?;
    let from = if copy { c.trimmed("copyFromFile").map(|file| File::open(c, file)).transpose()? } else { None };
    change_at(c, open.project, |p| {
        let at = open.get(p)?;
        let source = from.as_ref().unwrap_or(&open).get(p)?;
        let (step, result) = build(p, &at, &source)?;
        if let Some(step) = step {
            let h = history(p)?;
            p.execute(h, Box::new(step.shown_in(h.view))).map_err(refused)?;
        }
        Ok(result)
    })
}

pub(super) fn position(c: &ToolCall, ev: &Event, name: &str) -> ToolResult<usize> {
    let i = c.integer(name) as usize;
    let count = ev.instructions.len();
    if i < count {
        return Ok(i);
    }
    let start = if name == "afterIndex" { -1 } else { 0 };
    Err(ToolError::new(format!(
        "Event {} has {count} instructions; {name} must be {start} to {}.",
        ev.id,
        count as i64 - 1
    )))
}

pub(super) fn set_emevd_args(c: &ToolCall) -> ToolResult<Value> {
    commit(c, false, |p, o, _| {
        let ev = o.event(c.long("eventId"))?;
        let index = position(c, ev.event(), "instructionIndex")?;
        let script = o.data.script(o.content, ev.event());
        let mut edit = EventEdit::new(p)?;
        let changes = args::set(c, o, &script.lines[index], ev.lines()[index], &mut edit)?;
        if changes.is_empty() {
            return Ok((None, json!({"changed":0,"message":"The args already have these values."})));
        }
        let result = json!({"file":o.file.name,"eventId":ev.event().id,"instructionIndex":index,"changed":changes.len(),"changes":changes});
        Ok((edit.finish("Set instruction args"), result))
    })
}

pub(super) fn add_emevd_event(c: &ToolCall) -> ToolResult<Value> {
    let copy = c.value("copyFromEventId").as_i64();
    commit(c, copy.is_some(), |p, o, src| {
        let id = c.long("eventId");
        if id < 0 {
            return Err(ToolError::new("eventId must be 0 or more."));
        }
        let events = o.content.events();
        if o.content.with_id(id).is_some() {
            let next = core::next_free_id(events.iter().map(|ev| ev.event().id), id);
            return Err(ToolError::new(format!(
                "{} already has event {id}. Next free ID from there: {next}.",
                o.file.name
            )));
        }
        let (ev, added) = if let Some(from) = copy {
            let source = src.event(from)?.event();
            (core::copy_event(source, id), format!("copy of {} / {from}", src.file.name))
        } else {
            let rest = match c.trimmed("restBehavior").unwrap_or_default().to_ascii_lowercase().as_str() {
                "" | "default" | "0" => RestBehaviorType::Default,
                "restart" | "1" => RestBehaviorType::Restart,
                "end" | "2" => RestBehaviorType::End,
                "unknown3" | "3" => RestBehaviorType::Unknown3,
                _ => {
                    return Err(ToolError::new(format!(
                        "'{}' is not a rest behaviour; use Default, Restart or End.",
                        c.text("restBehavior")
                    )))
                }
            };
            (Event::new(id, rest), "empty".to_owned())
        };
        let result = json!({"file":o.file.name,"eventId":id,"added":added,"rest":ev.rest_behavior,"instructionCount":ev.instructions.len()});
        let mut step = EventEdit::new(p)?;
        let at = events.iter().position(|e| e.event().id > id).unwrap_or(events.len());
        step.insert_event(o.file.id, at, ev)?;
        Ok((step.finish("Add event"), result))
    })
}

pub(super) fn delete_emevd_event(c: &ToolCall) -> ToolResult<Value> {
    commit(c, false, |p, o, _| {
        let id = c.long("eventId");
        let ev = o.event(id)?;
        let calls: usize =
            o.content.events().iter().map(|e| core::call_lines(&o.data.script(o.content, e.event()), id).count()).sum();
        let selected = EmevdViews::of(p, history(p)?.view)?.event(p)?.is_some_and(|here| here.event.uid == ev.uid);
        let step = if selected {
            core::edits::delete_event(p, ev.uid)?
        } else {
            let mut step = EventEdit::new(p)?;
            step.remove_event(ev.uid)?;
            step.finish("Delete event")
        };
        let note=(calls>0).then(||format!("{calls} instruction(s) in {} still start event {id}; remove them with delete_emevd_instruction if they're no longer wanted.",o.file.name));
        Ok((step, json!({"file":o.file.name,"deletedEventId":id,"callsLeft":calls,"note":note})))
    })
}
