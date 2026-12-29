use super::*;
use ed_param::{
    mass_edit_engine::{self, OperationKind, Outcome},
    search_engine::{self, SearchKind},
};
use sb_settings::Localization;

const INTRO: &str = r#"MASS EDIT SYNTAX
A script is one or more commands separated by ';'. A command is stages separated by ':'.
Write \; or \: for a literal ; or : inside a value or search.
  param <param search>: <row search>: <field search>: <field operation> <arguments>;
  param <param search>: <row search>: <row operation> <arguments>;
  <global operation> <arguments>;
A search stage may join several searches with &&, and ! in front of a search negates it.
Do not use 'selection' searches: they depend on what the user has selected in the editor.

EXAMPLES
  param EquipParamWeapon: id 1000000: weight: = 2.5;
  param EquipParamWeapon: name Dagger: weight: * 1.2;
  param EquipParamWeapon: prop wepType 1 && !id 1000000: attackBasePhysics: + 10;

"#;

fn command(out: &mut String, words: &Localization, name: &str, args: &[&str], text: &str) {
    out.push_str("  ");
    out.push_str(name);
    for arg in args {
        out.push_str(" <");
        out.push_str(arg);
        out.push('>');
    }
    let wiki = words.get(text).trim();
    if !wiki.is_empty() {
        out.push_str(" : ");
        out.push_str(&wiki.replace('\n', " "));
    }
    out.push('\n');
}

pub(super) fn get_mass_edit_help(c: &ToolCall) -> ToolResult<String> {
    c.read(|p| {
        ParamPart.require(p)?;
        let others = !p.parts.get::<ParamBanks>()?.others.is_empty();
        let words = p.shared.get::<Localization>();
        let mut out = INTRO.to_owned();
        let searches = search_engine::help();
        for (kind, title) in [
            (SearchKind::Params, "PARAM SEARCH (first stage after 'param')"),
            (SearchKind::Rows, "ROW SEARCH (also used by find_rows)"),
            (SearchKind::Fields, "FIELD SEARCH"),
        ] {
            out.push_str(title);
            out.push('\n');
            for item in searches.iter().filter(|h| h.kind == kind && (others || !h.for_others)) {
                command(&mut out, &words, item.name, item.args, item.text);
            }
            out.push('\n');
        }
        let operations = mass_edit_engine::help();
        for (kind, title) in [
            (OperationKind::Global, "GLOBAL OPERATIONS"),
            (OperationKind::Row, "ROW OPERATIONS"),
            (OperationKind::Field, "FIELD OPERATIONS"),
            (OperationKind::Argument, "ARGUMENTS (an operation argument may be a value or one of these)"),
        ] {
            out.push_str(title);
            out.push('\n');
            for item in operations.iter().filter(|h| h.kind == kind && (others || !h.for_others)) {
                command(&mut out, &words, item.name, item.args, item.text);
            }
            if kind != OperationKind::Argument {
                out.push('\n');
            }
        }
        Ok(out)
    })
}

pub(super) fn mass_edit_syntax(c: &ToolCall) -> ToolResult<String> {
    get_mass_edit_help(c)
}

pub(super) fn run_mass_edit(c: &ToolCall) -> ToolResult<Value> {
    change(c, |p| {
        ParamPart.require(p)?;
        let view = p.parts.get::<ParamViews>()?.active();
        let script = c.text("script");
        if script.trim().is_empty() {
            return Err(ToolError::new("The script is empty."));
        }
        let result = mass_edit_engine::apply_while(p, view, script, || !c.is_cancelled())?;
        let name = match result.outcome {
            Outcome::Success => return Ok(json!({"success":true,"result":result.text})),
            Outcome::ParseError => "PARSE_ERROR",
            Outcome::OperationError => "OPERATION_ERROR",
        };
        Err(ToolError::new(format!("Mass edit failed ({name}): {}", result.text)))
    })
}
