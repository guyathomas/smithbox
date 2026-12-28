//! Insert or remove a structural unit. Use the editor's tree so that
//! parameter offsets, skip counts and block boundaries follow the lines.
use super::core::{ClipLine, ClipParam, EditEvents, Origin, Refusal, TreeEdit};
use super::*;

struct Applied {
    action: Option<EditEvents>,
    added: Option<usize>,
    count: usize,
    warnings: Option<Vec<String>>,
}

fn apply(
    p: &Project,
    o: &Opened,
    ev: &EventDoc,
    what: &str,
    modify: impl FnOnce(&mut TreeEdit) -> bool,
) -> ToolResult<Applied> {
    let script = o.data.script(o.content, ev.event());
    let mut tree = TreeEdit::new(&script);
    if !modify(&mut tree) {
        return Err(ToolError::new(format!("Couldn't {what}: the line isn't part of the event's structure.")));
    }
    let find = |id| o.data.resolve(o.file, id).map(|(_, e)| e.event());
    let review=core::review(&tree,&find).map_err(|why|match why {
        Refusal::Overflow{line,count}=>ToolError::new(format!("Couldn't {what}: the skip at line {line} would need to skip {count} lines, more than its count arg can hold.")),
        Refusal::Problems(kinds)=>ToolError::new(format!("Couldn't {what}: {kinds:?}.")),
    })?;
    if !review.worse.is_empty() {
        let issues = review
            .worse
            .iter()
            .map(|(kind, items)| {
                let details = items
                    .iter()
                    .map(|pr| format!("line {} {}", pr.line.map_or(-1, |n| n as i64), pr.detail))
                    .collect::<Vec<_>>()
                    .join("; ");
                format!("{kind:?}: {details}")
            })
            .collect::<Vec<_>>()
            .join(" | ");
        return Err(ToolError::new(format!(
            "Couldn't {what}: it would add problems to event {}: {issues}.",
            ev.event().id
        )));
    }
    let result = review.result;
    let warnings: Vec<_> = review
        .warnings
        .into_iter()
        .map(|pr| format!("{:?} at line {}: {}", pr.kind, pr.line.map_or(-1, |n| n as i64), pr.detail))
        .collect();
    let mut step = EventEdit::new(p)?;
    step.restructure(ev.uid, &result)?;
    Ok(Applied {
        action: step.finish("Change event instructions"),
        added: result.lines.iter().position(|origin| matches!(origin, Origin::New(_))),
        count: result.lines.len(),
        warnings: (!warnings.is_empty()).then_some(warnings),
    })
}

pub(super) fn insert_emevd_instruction(c: &ToolCall) -> ToolResult<Value> {
    let new = c.trimmed("instruction");
    let copy = c.integer("copyFromIndex") >= 0;
    if new.is_some() == copy {
        return Err(ToolError::new(
            "Give either 'instruction' (a new instruction) or 'copyFromIndex' (a copy of one), not both.",
        ));
    }
    edit::commit(c, copy, |p, o, from| {
        let ev = o.event(c.long("eventId"))?;
        let after =
            if c.integer("afterIndex") == -1 { None } else { Some(edit::position(c, ev.event(), "afterIndex")?) };
        let layouts = o.data.layouts(o.content);
        let (mut clip, source, dropped) = if let Some(name) = new {
            let (bank, id) = key(layouts.catalog, name)?;
            let def=layouts.catalog.find(bank,id).ok_or_else(||ToolError::new(format!("{bank}[{id}] has no layout for this game, so it can't be made new; copy an existing one with copyFromIndex instead.")))?;
            (ClipLine::new(layouts, def), format!("new {bank}[{id}]"), 0)
        } else {
            let id = c.value("copyFromEventId").as_i64().unwrap_or(ev.event().id);
            let src = from.event(id)?;
            let index = edit::position(c, src.event(), "copyFromIndex")?;
            let i = &src.event().instructions[index];
            let mut params: Vec<_> = src
                .event()
                .parameters
                .iter()
                .filter(|p| p.instruction_index == index as i64)
                .map(ClipParam::of)
                .collect();
            let dropped = if ev.uid == src.uid {
                0
            } else {
                let count = params.len();
                params.clear();
                count
            };
            let clip = ClipLine { bank: i.bank, id: i.id, args: i.arg_data.clone(), layer: i.layer, params };
            (clip, format!("copy of {} / {id} [{index}] ({}[{}])", from.file.name, i.bank, i.id), dropped)
        };
        let changes = args::fill(c, layouts, &mut clip)?;
        let result = apply(p, o, ev, "insert the instruction", |tree| tree.insert_after(after, vec![clip]))?;
        let note=(dropped>0).then(||format!("The source instruction had {dropped} parameter(s) from its own event; they weren't copied, so the copy uses its stored values."));
        let answer = json!({"file":o.file.name,"eventId":ev.event().id,"inserted":source,"instructionIndex":result.added.map_or(-1,|n|n as i64),
            "instructionCount":result.count,"args":(!changes.is_empty()).then_some(changes),"note":note,"warnings":result.warnings});
        Ok((result.action, answer))
    })
}

pub(super) fn delete_emevd_instruction(c: &ToolCall) -> ToolResult<Value> {
    edit::commit(c, false, |p, o, _| {
        let ev = o.event(c.long("eventId"))?;
        let at = edit::position(c, ev.event(), "instructionIndex")?;
        let i = &ev.event().instructions[at];
        let result = apply(p, o, ev, "delete the instruction", |tree| {
            let leads = core::unit_leads(tree.script, &tree.tree, &[at]);
            tree.delete(&leads)
        })?;
        let answer = json!({"file":o.file.name,"eventId":ev.event().id,"deleted":format!("{}[{}] at {at}",i.bank,i.id),
            "instructionsRemoved":ev.lines().len().saturating_sub(result.count),"instructionCount":result.count,"warnings":result.warnings});
        Ok((result.action, answer))
    })
}
