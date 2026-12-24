//! Lines from a template, and a template from lines (`Framework/EmevdTemplates.cs`). `EmevdTemplates.FromGroup` isn't here: it makes
//! the templates that come with the program, which `Claude/Tools/EmevdEditorCheck` does.

use sb_scripts::emevd::{ArgRole, ArgType, ArgValue, DecodedArg, Event, Instruction, RestBehaviorType};
use sb_scripts::tae::ParamValue;

use crate::emevd_core::{
    arg_name, int_of, BlockKind, ClipLine, ClipParam, EmevdTemplate, Line, Script, TemplateField, TemplateLine,
    TemplateParam, TemplateUse,
};

/// Pairs of hex digits.
fn bytes_of(hex: &str) -> Option<Vec<u8>> {
    let digit = |digit: &u8| char::from(*digit).to_digit(16).map(|digit| digit as u8);
    let (pairs, rest) = hex.as_bytes().as_chunks::<2>();
    let bytes = pairs.iter().map(|[high, low]| Some(digit(high)? << 4 | digit(low)?)).collect();
    if rest.is_empty() {
        bytes
    } else {
        None
    }
}

/// A value as an argument of a type, or `None` when it doesn't fit.
fn encode(of: ArgType, value: f64) -> Option<Vec<u8>> {
    if of == ArgType::F32 {
        return Some((value as f32).to_le_bytes().to_vec());
    }
    let whole = value as i64;
    // The 32 bits of a negative number, as everywhere in the editor
    let fitting = match of {
        ArgType::U32 if (i64::from(i32::MIN)..0).contains(&whole) => i64::from(whole as i32 as u32),
        _ => whole,
    };
    if whole as f64 != value {
        return None;
    }
    Some(match of.from_int(fitting)? {
        ArgValue::U8(value) => value.to_le_bytes().to_vec(),
        ArgValue::S8(value) => value.to_le_bytes().to_vec(),
        ArgValue::U16(value) => value.to_le_bytes().to_vec(),
        ArgValue::S16(value) => value.to_le_bytes().to_vec(),
        ArgValue::U32(value) => value.to_le_bytes().to_vec(),
        ArgValue::S32(value) => value.to_le_bytes().to_vec(),
        ArgValue::F32(value) => value.to_le_bytes().to_vec(),
    })
}

/// The lines of a template with a value for each field, or what is wrong. A value that is missing is the field's default.
pub fn build(template: &EmevdTemplate, values: &[f64]) -> Result<Vec<ClipLine>, String> {
    let line = |line: &TemplateLine| {
        let args = bytes_of(line.args.as_deref().unwrap_or_default());
        let args = args.ok_or_else(|| format!("{:?} are no bytes", line.args.as_deref().unwrap_or_default()))?;
        Ok(ClipLine { bank: line.bank, id: line.id, args, layer: line.layer, params: Vec::new() })
    };
    let mut lines = template.lines.iter().map(line).collect::<Result<Vec<_>, String>>()?;
    for (at, field) in template.fields.iter().enumerate() {
        let value = values.get(at).copied().unwrap_or(field.default);
        let name = field.name.as_deref().unwrap_or_default();
        for of in &field.uses {
            let end = of.offset.checked_add(of.arg_type.size() as i32);
            let range = usize::try_from(of.offset).ok().zip(end).map(|(start, end)| start..end as usize);
            let line = usize::try_from(of.line).ok().and_then(|line| lines.get_mut(line));
            let place = line.zip(range).and_then(|(line, range)| line.args.get_mut(range));
            let place = place.ok_or_else(|| format!("{name}: use outside line {}", of.line))?;
            let bytes = encode(of.arg_type, value)
                .ok_or_else(|| format!("{name}: {} doesn't fit {}", ParamValue::F64(value), of.arg_type.name()))?;
            place.copy_from_slice(&bytes);
        }
    }
    for param in &template.parameters {
        let line = usize::try_from(param.line).ok().and_then(|line| lines.get_mut(line));
        let TemplateParam { target, source, size, unk_id, .. } = *param;
        line.into_iter().for_each(|line| line.params.push(ClipParam { target, source, size, unk_id }));
    }
    Ok(lines)
}

/// Built lines, of one copy or of several, as a new event.
pub fn make_event(template: &EmevdTemplate, id: i64, lines: &[ClipLine]) -> Event {
    let rest = match template.rest_behavior {
        1 => RestBehaviorType::Restart,
        2 => RestBehaviorType::End,
        3 => RestBehaviorType::Unknown3,
        _ => RestBehaviorType::Default,
    };
    let instruction =
        |line: &ClipLine| Instruction { layer: line.layer, ..Instruction::new(line.bank, line.id, line.args.clone()) };
    Event {
        instructions: lines.iter().map(instruction).collect(),
        parameters: lines
            .iter()
            .enumerate()
            .flat_map(|(at, line)| line.params.iter().map(move |of| of.at(at)))
            .collect(),
        ..Event::new(id, rest)
    }
}

type Uses<'s, 'a> = Vec<(&'s Line<'a>, &'s DecodedArg<'a>)>;

/// A template of some lines of an event, in this order, with the parameters that write them. Every argument that refers to something
/// is a field, and those with the same value and role are one.
pub fn from_lines(script: &Script, lines: &[usize], name: &str) -> EmevdTemplate {
    let place = |line: usize| lines.iter().position(|of| *of == line);
    let line = |line: &usize| {
        let Instruction { bank, id, arg_data, layer, .. } = &script.event.instructions[*line];
        let args = arg_data.iter().map(|byte| format!("{byte:02X}")).collect();
        TemplateLine { bank: *bank, id: *id, args: Some(args), layer: *layer }
    };
    let param = |param: &sb_scripts::emevd::Parameter| {
        let ClipParam { target, source, size, unk_id } = ClipParam::of(param);
        let line = place(usize::try_from(param.instruction_index).ok()?)? as i32;
        Some(TemplateParam { line, target, source, size, unk_id })
    };

    // By their role and value, in the order of the lines
    let mut groups: Vec<((ArgRole, i64), Uses)> = Vec::new();
    for line in lines.iter().map(|line| &script.lines[*line]) {
        for arg in line.args().iter().filter(|arg| arg.def.role != ArgRole::None && is_fillable(line, arg)) {
            let key = (arg.def.role, int_of(arg.value));
            match groups.iter_mut().find(|(of, _)| *of == key) {
                Some((_, uses)) => uses.push((line, arg)),
                None => groups.push((key, vec![(line, arg)])),
            }
        }
    }
    let field = |((role, value), uses): ((ArgRole, i64), Vec<(&Line, &DecodedArg)>)| {
        let of = |(line, arg): &(&Line, &DecodedArg)| TemplateUse {
            line: place(line.index).unwrap_or_default() as i32,
            offset: arg.offset as i32,
            arg_type: arg.def.arg_type,
        };
        TemplateField {
            name: Some(field_name(&uses)),
            role,
            role_type: uses[0].1.def.role_type.clone(),
            default: value as f64,
            uses: uses.iter().map(of).collect(),
        }
    };
    EmevdTemplate {
        name: Some(name.to_owned()),
        category: Some(category_of(script, lines).to_owned()),
        rest_behavior: script.event.rest_behavior as i32,
        lines: lines.iter().map(line).collect(),
        parameters: script.event.parameters.iter().filter_map(param).collect(),
        fields: groups.into_iter().map(field).collect(),
        ..EmevdTemplate::default()
    }
}

/// An integer that no parameter writes, and that isn't a skip count or a label.
fn is_fillable(line: &Line, arg: &DecodedArg) -> bool {
    let is_flow = line.flow_offset == Some(arg.offset) && matches!(line.kind, BlockKind::Skip | BlockKind::Goto);
    arg.def.arg_type != ArgType::F32 && line.param(arg.offset).is_none() && !is_flow
}

fn field_name(uses: &[(&Line, &DecodedArg)]) -> String {
    let mut names: Vec<String> = Vec::new();
    for (_, arg) in uses {
        let name = arg.def.display_name();
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let name = match &names[..] {
        [name] => name.clone(),
        [first, second, rest @ ..] => format!("{first} / {second}{}", if rest.is_empty() { "" } else { "…" }),
        [] => arg_name(uses[0].1),
    };
    let (line, arg) = uses[0];
    match line.kind == BlockKind::Call && line.flow_offset == Some(arg.offset) {
        true => format!("{name} (called event)"),
        false => name,
    }
}

/// A heading for the list, from the names of the instructions. Nothing depends on it.
fn category_of(script: &Script, lines: &[usize]) -> &'static str {
    let lines = lines.iter().map(|line| &script.lines[*line]);
    let lines = lines.filter(|line| matches!(line.kind, BlockKind::Command | BlockKind::Call));
    let names: Vec<_> = lines.map(|line| line.name().to_ascii_lowercase()).collect();
    let any = |words: &[&str]| names.iter().any(|name| words.iter().any(|word| name.contains(word)));
    let categories: [(&str, &[&str]); 6] = [
        ("Bosses", &["boss"]),
        ("Items", &["item", "treasure", "award"]),
        ("Cutscenes", &["cutscene"]),
        ("Effects", &["bullet", "sfx", "speffect"]),
        ("Objects", &["object", "asset", "objact"]),
        ("Characters", &["character", "ai", "animation"]),
    ];
    match categories.iter().find(|(_, words)| any(words)) {
        Some((category, _)) => category,
        None if !names.is_empty() && names.iter().all(|name| name.starts_with("initialize")) => "Event Calls",
        None => "Other",
    }
}

/// The first ten different instructions, for the description.
pub fn outline(script: &Script) -> String {
    let mut names: Vec<String> = Vec::new();
    for line in &script.lines {
        let is_shown = matches!(line.kind, BlockKind::Command | BlockKind::Call | BlockKind::Wait);
        let name = line.name();
        if is_shown && names.len() < 10 && !names.contains(&name) {
            names.push(name);
        }
    }
    names.join(", ")
}
