use super::*;
use sb_scripts::emevd::ArgRole;
use std::collections::BTreeSet;
use std::fmt::Write;

pub(super) fn list_emevd_files(c: &ToolCall) -> ToolResult<Value> {
    let filter = c.text("filter").trim().to_lowercase();
    c.read(|p| {
        let files: Vec<_> = data(p)?
            .files()
            .iter()
            .filter(|f| f.name.to_lowercase().contains(&filter))
            .map(|f| {
                json!({
                    "name":f.name,"path":f.path.as_str(),"inProject":f.in_project().then_some(true),
                    "events":f.content().map(|content|content.events().len()),
                    "modified":f.doc().is_some_and(|d|p.documents().is_unsaved(d)).then_some(true)
                })
            })
            .collect();
        Ok(json!({"count":files.len(),"files":files}))
    })
}
fn name(ev: &Event) -> Option<&str> {
    ev.name.as_deref().filter(|n| !n.trim().is_empty())
}

pub(super) fn list_emevd_events(c: &ToolCall) -> ToolResult<Value> {
    let open = File::required(c)?;
    let filter = c.text("filter").trim().to_lowercase();
    c.read_at(open.project, |p| {
        let o = open.get(p)?;
        let instruction = c.given("instruction").map(|s| key(&o.data.catalog, s)).transpose()?;
        let events: Vec<_> = o
            .content
            .events()
            .iter()
            .map(EventDoc::event)
            .filter(|ev| {
                ev.id.to_string().contains(&filter) || name(ev).is_some_and(|n| n.to_lowercase().contains(&filter))
            })
            .filter(|ev| instruction.is_none_or(|k| ev.instructions.iter().any(|i| (i.bank, i.id) == k)))
            .map(|ev| {
                json!({"id":ev.id,"name":name(ev),"instructions":ev.instructions.len(),
                "parameters":(!ev.parameters.is_empty()).then_some(ev.parameters.len()),
                "rest":(ev.rest_behavior!=RestBehaviorType::Default).then_some(ev.rest_behavior)})
            })
            .collect();
        Ok(json!({"file":o.file.name,"count":events.len(),"events":events}))
    })
}

pub(super) fn get_emevd_event(c: &ToolCall) -> ToolResult<Value> {
    let open = File::required(c)?;
    c.read_at(open.project, |p| {
        let o=open.get(p)?;
        let ev=o.event(c.long("eventId"))?.event();
        let script=o.data.script(o.content,ev);
        let instructions:Vec<_> = script.lines.iter().map(|line|{
            let i=line.instruction;
            let args=line.args.as_ref().map(|args|args.iter().map(|arg|{
                let value=ui::value_text(o.data,arg);
                let number=arg.value.as_int().map(|n|n.to_string()).filter(|n|*n!=value);
                let param=line.param(arg.offset).map(|slot|format!("X{}_{}",slot.source_start_byte,slot.byte_count));
                json!({"name":core::arg_name(arg),"type":arg.def.arg_type.name(),"value":value,"number":number,"param":param})
            }).collect::<Vec<_>>());
            json!({"index":line.index,"key":format!("{}[{}]",i.bank,i.id),
                "name":line.def.and_then(|d|d.name.as_deref()).filter(|n|!n.trim().is_empty()),
                "layer":i.layer,"args":args,"raw":(!line.fits()).then(||ui::hex(&i.arg_data)),
                "problem":(!line.fits()).then(||problem(line))})
        }).collect();
        Ok(json!({"file":o.file.name,"id":ev.id,"name":name(ev),"rest":ev.rest_behavior,
            "modified":p.documents().is_unsaved(o.content.doc).then_some(true),"instructions":instructions}))
    })
}

pub(super) fn select_emevd_event(c: &ToolCall) -> ToolResult<Value> {
    let open = File::required(c)?;
    c.navigate(|p| {
        let o = open.get(p)?;
        let ev = o.event(c.long("eventId"))?;
        let target = ev.lines().get(c.integer("instructionIndex") as usize).copied().unwrap_or(ev.uid);
        let selected = format!("{} / {}", o.file.name, ev.event().id);
        EmevdViews::jump_to(p, history(p)?.view, target)?;
        Ok(json!({"selected":selected,"note":"Shown in the EMEVD Editor."}))
    })
}

pub(super) fn emevd_instructions(c: &ToolCall) -> ToolResult<String> {
    let catalog = c.read(|p| Ok(data(p)?.catalog.clone()))?;
    let mut output=format!("EMEVD INSTRUCTIONS ({})\nbank[id] Name(argument: type [enum] [refers to], ...). Arguments are passed by name or position.\n",catalog.game.as_deref().unwrap_or_default());
    let mut enums = BTreeSet::new();
    let mut classes: Vec<_> = catalog.classes.values().collect();
    classes.sort_by_key(|cls| cls.bank);
    for cls in classes {
        let _ = writeln!(output, "\n## {} {}", cls.bank, cls.display_name());
        let mut instr: Vec<_> = cls.instructions.values().collect();
        instr.sort_by_key(|i| i.id);
        for i in instr {
            let args = i
                .args
                .iter()
                .map(|a| {
                    let mut arg = format!("{}: {}", a.display_name(), a.arg_type.name());
                    if let Some(key) = a.enum_key.as_deref().filter(|k| !k.is_empty()) {
                        let name = catalog.find_enum(key).map_or(key, |en| en.display_name());
                        let _ = write!(arg, " enum {name}");
                        enums.insert(key);
                    }
                    if a.role != ArgRole::None {
                        let _ = write!(arg, " ({:?})", a.role);
                    }
                    if a.optional {
                        arg.push_str(" optional");
                    }
                    arg
                })
                .collect::<Vec<_>>()
                .join(", ");
            let repeat = if i.repeat_last_arg { " (last argument repeats)" } else { "" };
            let _ = writeln!(output, "{} {}({args}){repeat}", core::key_of(i.bank, i.id), i.display_name());
        }
    }
    let mut header = true;
    for en in enums.into_iter().filter_map(|key| catalog.find_enum(key)) {
        if header {
            output.push_str("\n## Enums\n");
            header = false;
        }
        let mut keys: Vec<_> = en.values.keys().copied().collect();
        keys.sort_unstable();
        let values = keys
            .iter()
            .map(|k| format!("{k}={}", en.value_name(*k).unwrap_or_default()))
            .collect::<Vec<_>>()
            .join(", ");
        let _ = writeln!(output, "{}: {values}", en.display_name());
    }
    Ok(output)
}
