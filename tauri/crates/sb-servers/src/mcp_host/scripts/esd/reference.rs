use super::*;
use ed_esd::esd_core::catalog::CallDef;
use std::{collections::BTreeSet, fmt::Write};

const KINDS: [ScriptKind; 6] =
    [ScriptKind::Talk, ScriptKind::Chr, ScriptKind::Menu, ScriptKind::Event, ScriptKind::AI, ScriptKind::Other];

pub(super) fn esd_functions(c: &ToolCall) -> ToolResult<String> {
    c.read(|p| {
        let catalog = bank(p)?.catalog.as_ref().ok_or_else(|| {
            ToolError::new("The ESD Editor is not enabled for this project, or its catalogue isn't loaded.")
        })?;
        let given = c.text("kind").trim();
        let kind = KINDS.into_iter().find(|k| k.name().eq_ignore_ascii_case(given)).ok_or_else(|| {
            ToolError::new(format!("Unknown kind '{given}'. Use one of: talk, chr, menu, event, ai, other."))
        })?;
        let defs = catalog.of(kind).ok_or_else(|| {
            let available = KINDS
                .iter()
                .filter_map(|k| catalog.of(*k).map(|d| d.kind.as_str()))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
                .join(", ");
            ToolError::new(format!(
                "The {} catalogue has nothing for {} scripts. It has: {available}.",
                catalog.game,
                kind.name()
            ))
        })?;
        let mut output = format!("ESD {} SCRIPTS ({})\n", kind.name().to_ascii_uppercase(), catalog.game);
        let mut enums = BTreeSet::new();
        let mut commands: Vec<_> = defs.commands.values().collect();
        commands.sort_by_key(|c| (c.bank, c.id));
        output.push_str("\n## Commands (bank:id)\n");
        for def in commands {
            describe(&mut output, &mut enums, def, true);
        }
        let mut functions: Vec<_> = defs.functions.values().collect();
        functions.sort_by_key(|f| f.id);
        output.push_str("\n## Functions (id)\n");
        for def in functions {
            describe(&mut output, &mut enums, def, false);
        }
        let mut header = true;
        for def in enums.into_iter().filter_map(|key| defs.find_enum(key)) {
            if header {
                output.push_str("\n## Enums\n");
                header = false;
            }
            let mut entries: Vec<_> = def.values.iter().collect();
            entries.sort_by_key(|(n, _)| **n);
            let text = entries.iter().map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>().join(", ");
            let _ = writeln!(output, "{}: {text}", def.name);
        }
        Ok(output)
    })
}

fn describe<'a>(out: &mut String, enums: &mut BTreeSet<&'a str>, def: &'a CallDef, command: bool) {
    if command {
        let _ = write!(out, "{}:", def.bank);
    }
    let _ = write!(out, "{} {}(", def.id, def.name.as_deref().unwrap_or_default());
    for (i, arg) in def.args.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        let _ = write!(out, "{}: {}", arg.name.as_deref().unwrap_or_default(), arg.value_type);
        if let Some(en) = arg.enum_name.as_deref().filter(|s| !s.is_empty()) {
            let _ = write!(out, " enum {en}");
            enums.insert(en);
        }
        if let Some(role) = arg.role.as_deref().filter(|s| !s.is_empty()) {
            let _ = write!(out, " ({role})");
        }
        if arg.optional {
            out.push_str(" optional");
        }
    }
    out.push(')');
    if let Some(ret) = def.returns.as_ref().filter(|_| !command) {
        let en = ret.enum_name.as_deref().filter(|s| !s.is_empty());
        if let Some(ty) = ret.value_type.as_deref().filter(|s| !s.is_empty()) {
            let _ = write!(out, " -> {ty}");
            if let Some(en) = en {
                let _ = write!(out, " enum {en}");
            }
        }
        if let Some(en) = en {
            enums.insert(en);
        }
    }
    if let Some(comment) = def.comment.as_deref().filter(|s| !s.trim().is_empty()) {
        let _ = write!(out, "  // {}", comment.replace('\n', " ").trim());
    }
    out.push('\n');
}
