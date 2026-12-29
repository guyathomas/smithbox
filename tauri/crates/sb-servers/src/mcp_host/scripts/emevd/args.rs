use super::*;

/// Resolve all positions and encode all replacements before constructing the editor action.
fn named<'a, 'd>(args: &'a [DecodedArg<'d>], given: &str) -> ToolResult<&'a DecodedArg<'d>> {
    let key = given.trim();
    if key.is_empty() {
        return Err(ToolError::new("An arg name is required."));
    }
    if let Ok(index) = key.parse::<i32>() {
        return args.get(index as usize).ok_or_else(|| {
            ToolError::new(format!(
                "The instruction has {} args; position must be 0 to {}.",
                args.len(),
                args.len() as i64 - 1
            ))
        });
    }
    args.iter()
        .find(|a| {
            core::arg_name(a).eq_ignore_ascii_case(key)
                || a.def.name.as_deref().is_some_and(|name| name.eq_ignore_ascii_case(key))
        })
        .ok_or_else(|| {
            let names = args.iter().map(core::arg_name).collect::<Vec<_>>().join(", ");
            ToolError::new(format!("The instruction has no arg '{key}'. Args: {names}."))
        })
}

fn encode(layouts: Layouts, arg: &DecodedArg, text: &str) -> ToolResult<Vec<u8>> {
    let s = text.trim();
    let name = core::arg_name(arg);
    let invalid = || ToolError::new(format!("'{text}' is not a number for {name}."));
    let ty = arg.def.arg_type;
    let value = if ty == ArgType::F32 {
        let number = s.parse::<f32>().ok().filter(|n| n.is_finite()).ok_or_else(invalid)?;
        ArgValue::F32(number)
    } else {
        let n = if let Ok(n) = s.parse::<i64>() {
            n
        } else {
            let en = arg.def.enum_key.as_deref().and_then(|key| layouts.catalog.find_enum(key)).ok_or_else(invalid)?;
            let values = || en.values.keys().filter_map(|i| en.value_name(*i).map(|v| (*i, v)));
            values().find_map(|(i, v)| v.eq_ignore_ascii_case(s).then_some(i)).ok_or_else(|| {
                let names = values().take(30).map(|(_, v)| v).collect::<Vec<_>>().join(", ");
                ToolError::new(format!("'{text}' is not a value of {name}. Values: {names}."))
            })?
        };
        ty.from_int(n).ok_or_else(|| {
            let (min, max) = core::range_of(ty);
            ToolError::new(format!("{n} is out of range for {name} ({}: {min} to {max}).", ty.name()))
        })?
    };
    Ok(layouts.encode(value))
}

const NOTE: &str = "This arg is filled from the event's parameters at run time; only its default changed.";

pub(super) fn set(c: &ToolCall, open: &Opened, line: &Line, uid: u32, step: &mut EventEdit) -> ToolResult<Vec<Value>> {
    let pairs =
        c.value("args").as_object().filter(|a| !a.is_empty()).ok_or_else(|| ToolError::new("No args given."))?;
    let i = line.instruction;
    if !line.fits() {
        return Err(ToolError::new(format!(
            "Instruction {} ({}[{}]) doesn't fit a known layout ({}), so its args can't be set by name.",
            line.index,
            i.bank,
            i.id,
            problem(line)
        )));
    }
    let mut changes = Vec::new();
    let mut offsets = std::collections::HashSet::new();
    for (key, text) in pairs {
        let arg = named(line.args(), key)?;
        if !offsets.insert(arg.offset) {
            return Err(ToolError::new(format!("{} was supplied twice.", core::arg_name(arg))));
        }
        let name = core::arg_name(arg);
        let text = text.as_str().ok_or_else(|| ToolError::new(format!("No value given for {name}.")))?;
        let bytes = encode(open.data.layouts(open.content), arg, text)?;
        if i.arg_data[arg.offset..].starts_with(&bytes) {
            continue;
        }
        step.set_args(uid, arg.offset, &bytes)?;
        changes.push(json!({"arg":name,"from":ui::value_text(open.data,arg),"to":text.trim(),
            "note":line.param(arg.offset).is_some().then_some(NOTE)}));
    }
    Ok(changes)
}

pub(super) fn fill(c: &ToolCall, layouts: Layouts, clip: &mut core::ClipLine) -> ToolResult<Vec<Value>> {
    let Some(pairs) = c.value("args").as_object().filter(|a| !a.is_empty()) else { return Ok(Vec::new()) };
    let error = |problem: &str| {
        ToolError::new(format!(
            "{}[{}] doesn't fit a known layout ({problem}), so its args can't be set by name.",
            clip.bank, clip.id
        ))
    };
    let def = layouts.catalog.find(clip.bank, clip.id).ok_or_else(|| error("No layout"))?;
    let args = sb_scripts::emevd::decode(def, &clip.args, layouts.big_endian)
        .map_err(|_| error(&format!("{} bytes fit no form of the layout", clip.args.len())))?;
    let mut changes = Vec::new();
    let mut offsets = std::collections::HashSet::new();
    for (key, text) in pairs {
        let arg = named(&args, key)?;
        if !offsets.insert(arg.offset) {
            return Err(ToolError::new(format!("{} was supplied twice.", core::arg_name(arg))));
        }
        let name = core::arg_name(arg);
        let text = text.as_str().ok_or_else(|| ToolError::new(format!("No value given for {name}.")))?;
        let bytes = encode(layouts, arg, text)?;
        clip.args[arg.offset..arg.offset + bytes.len()].copy_from_slice(&bytes);
        changes.push(json!({"arg":name,"value":text.trim(),"note":clip.params.iter().any(|p|p.target==arg.offset as i64).then_some(NOTE)}));
    }
    Ok(changes)
}
