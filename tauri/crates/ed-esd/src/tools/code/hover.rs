//! What is shown about a command or function of a script that the mouse rests on (`EsdHoverDocs.cs`). The arguments and types are from
//! the catalogue, the descriptions from [`ScriptDocs`].

use sb_contract::{ProjectType, Result};
use sb_core::script_docs::{ScriptDoc, ScriptDocs, ScriptHover, ScriptHoverParam};
use sb_settings::Localization;

use super::names::CodeNames;
use super::HoverCode;
use crate::esd_core::catalog::{CallDef, KindCatalog};
use crate::esd_core::expr_text::function_id;

/// The most values of an enum that are listed.
const MOST_VALUES: usize = 12;

/// The text up to a place that is counted in UTF-16 units, and the rest.
fn split_at(text: &str, place: usize) -> (&str, &str) {
    let mut units = 0;
    let at = text.char_indices().find(|(_, letter)| {
        units += letter.len_utf16();
        units > place
    });
    text.split_at(at.map_or(text.len(), |(at, _)| at))
}

pub(super) fn hover(
    words: &Localization,
    game: ProjectType,
    catalog: Option<&KindCatalog>,
    of: &HoverCode,
) -> Result<Option<ScriptHover>> {
    let Some(catalog) = catalog else { return Ok(None) };
    let (before, rest) = split_at(&of.line, of.start);
    let (word, after) = split_at(rest, of.end.saturating_sub(of.start));
    if !after.trim_start().starts_with('(') {
        return Ok(None);
    }
    let docs = ScriptDocs::of("ESD/Docs", game);
    let of = Of { words, catalog, docs: &docs, name: word };
    let command = || Some(of.command(CodeNames::new(Some(catalog)).find(word).ok()?));
    let function = || Some(of.function(function_id(word, Some(catalog))?));
    // Alone in its line it is a command. In a test or an argument it is a function
    Ok(match before.trim().is_empty() {
        true => command().or_else(function),
        false => function().or_else(command),
    })
}

struct Of<'a> {
    words: &'a Localization,
    catalog: &'a KindCatalog,
    docs: &'a ScriptDocs,
    name: &'a str,
}

fn filled(text: &Option<String>) -> Option<&str> {
    text.as_deref().filter(|text| !text.is_empty())
}

impl Of<'_> {
    fn doc(&self, of: &str, bank: Option<i32>, id: i32) -> Option<&ScriptDoc> {
        self.docs.entries.iter().find(|doc| {
            doc.of.as_deref() == Some(of)
                && doc.kind.as_deref().is_some_and(|kind| kind.eq_ignore_ascii_case(&self.catalog.kind))
                && (bank.is_none() || doc.bank == bank)
                && doc.id == Some(id)
        })
    }

    fn command(&self, (bank, id): (i32, i32)) -> ScriptHover {
        let def = self.catalog.command(bank, id);
        let note = self.words.format("ESD_Hover_Command_Id", &[&bank, &id]);
        self.of(def, self.doc("Command", Some(bank), id), note, None)
    }

    fn function(&self, id: i64) -> ScriptHover {
        let number = i32::try_from(id).ok();
        let def = number.and_then(|id| self.catalog.function(id));
        let doc = number.and_then(|id| self.doc("Function", None, id));
        let note = self.words.format("ESD_Hover_Function_Id", &[&id]);
        self.of(def, doc, note, def.and_then(|def| self.returns(def)))
    }

    fn of(&self, def: Option<&CallDef>, doc: Option<&ScriptDoc>, note: String, returns: Option<String>) -> ScriptHover {
        let mut notes = vec![note];
        if let Some(old) = def.map(|def| def.old_names.join(", ")).filter(|old| !old.is_empty()) {
            notes.push(self.words.format("ESD_Hover_Old_Names", &[&old]));
        }
        let param = |arg: &crate::esd_core::catalog::ArgDef| ScriptHoverParam {
            name: arg.name.clone().unwrap_or_default(),
            format: self.form(filled(&Some(arg.value_type.clone())), filled(&arg.role), filled(&arg.enum_name)),
            description: arg.comment.clone().unwrap_or_default(),
            optional: arg.optional,
        };
        let hover = ScriptHover {
            description: def.and_then(|def| def.comment.clone()).unwrap_or_default(),
            params: def.into_iter().flat_map(|def| &def.args).map(param).collect(),
            returns: returns.unwrap_or_default(),
            notes,
            ..ScriptHover::default()
        };
        let mut hover = hover.with(doc);
        let args =
            hover.params.iter().map(|arg| if arg.optional { format!("[{}]", arg.name) } else { arg.name.clone() });
        hover.signature = format!("{}({})", self.name, args.collect::<Vec<_>>().join(", "));
        if !hover.returns.is_empty() {
            hover.signature += &format!(" → {}", hover.returns);
        }
        hover
    }

    fn returns(&self, def: &CallDef) -> Option<String> {
        let of = def.returns.as_ref();
        let form = of.map(|of| self.form(filled(&of.value_type), None, filled(&of.enum_name))).unwrap_or_default();
        let form = if form.is_empty() && def.binary_return { "bool".to_owned() } else { form };
        let name = of.and_then(|of| filled(&of.name));
        Some(match name {
            None => form,
            Some(name) if form.is_empty() => name.to_owned(),
            Some(name) => format!("{name} ({form})"),
        })
    }

    /// `enum; refers to: EventFlag; Team: 0 = None, 1 = Player`
    fn form(&self, value_type: Option<&str>, role: Option<&str>, enum_name: Option<&str>) -> String {
        let mut parts = Vec::new();
        parts.extend(value_type.filter(|of| *of != "enum" || enum_name.is_none()).map(str::to_owned));
        parts.extend(role.map(|role| self.words.format("ESD_Hover_Role", &[&role])));
        if let Some(name) = enum_name {
            parts.push(match self.catalog.find_enum(name) {
                Some(list) => {
                    let mut values: Vec<_> = list.values.iter().collect();
                    values.sort_unstable_by_key(|(value, _)| **value);
                    let mut shown: Vec<_> =
                        values.iter().take(MOST_VALUES).map(|(value, name)| format!("{value} = {name}")).collect();
                    if values.len() > MOST_VALUES {
                        shown.push("…".to_owned());
                    }
                    format!("{name}: {}", shown.join(", "))
                }
                None => name.to_owned(),
            });
        }
        parts.join("; ")
    }
}
