//! What is shown about a word of a script that the mouse rests on (`EmevdCodeView.Hover`): the layout of an instruction, what a value
//! refers to, and what a parameter of the event is used for and who passes it.

use sb_contract::{Project, Result};
use sb_scripts::emevd::{ArgRole, ArgValue, DecodedArg, InstrDef};
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

use super::names::slot;
use super::{file_of, names, read_line, signature, words, HoverCode, Language};
use crate::emevd_core::{
    arg_name, call_lines, id_of, int_of, is_passed, slot_uses, uses, BlockKind, Content, EmevdData, EventFile, Line,
    RoleUse, Script, Slot,
};
use crate::ui::Roles;

/// The most notes of one kind.
const MOST: usize = 6;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdCodeHover")]
pub struct Hover {
    pub signature: String,
    /// An empty line starts a paragraph.
    pub description: String,
    pub params: Vec<HoverParam>,
    pub notes: Vec<String>,
    /// Nobody has confirmed the layout in the game.
    pub unverified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdCodeHoverParam")]
pub struct HoverParam {
    pub name: String,
    pub format: String,
    pub optional: bool,
}

/// The byte at a place that is counted in UTF-16 units.
fn byte_at(line: &str, place: usize) -> usize {
    let mut units = 0;
    let at = line.char_indices().find(|(_, letter)| {
        units += letter.len_utf16();
        units > place
    });
    at.map_or(line.len(), |(at, _)| at)
}

pub(super) fn hover(project: &Project, args: &HoverCode) -> Result<Option<Hover>> {
    let data = EmevdData::of(project)?;
    let (file, content) = file_of(data, args.file)?;
    let (names, words) = (names(project)?, words(project));
    let language = Language { layouts: data.layouts(content), names: &names };
    let line = &args.line;
    let (start, end) = (byte_at(line, args.start), byte_at(line, args.end));
    let word = line.get(start..end).unwrap_or_default();
    if line[end..].trim_start().starts_with('(') {
        let def = names.def(language.layouts.catalog, word);
        return Ok(def.map(|def| of_instruction(language, &words, word, def)));
    }

    let Some((event, spans)) = read_line(language, line) else { return Ok(None) };
    let script = Script::new(language.layouts, &event);
    let line_of = &script.lines[0];
    let span = spans.iter().find(|span| (span.start..span.end).contains(&start));
    let Some((span, arg)) = span.and_then(|span| Some((span, line_of.arg_at(span.offset as i64)?))) else {
        return Ok(None);
    };
    let of = Of { data, file, content, words: &words, roles: Roles::new(project, file) };
    if let Some(param) = line_of.param(arg.offset) {
        let slot = slot(word).map(|_| Slot { source: param.source_start_byte, size: param.byte_count });
        return Ok(slot.zip(args.event).and_then(|(slot, event)| of.slot(word, event, slot)));
    }
    Ok(of.value(&line[span.start..span.end], line_of, arg))
}

fn of_instruction(language: Language, words: &Localization, word: &str, def: &InstrDef) -> Hover {
    let catalog = language.layouts.catalog;
    let param = |arg: &sb_scripts::emevd::ArgDef| {
        let list = arg.enum_key.as_deref().and_then(|list| catalog.find_enum(list));
        let mut format = arg.arg_type.name().to_owned();
        if let Some(list) = list {
            format += &format!(", {}", list.display_name());
        }
        if arg.role != ArgRole::None {
            format += &format!(", {:?}", arg.role);
        }
        HoverParam { name: arg.display_name(), format, optional: arg.optional }
    };
    let class = catalog.classes.get(&def.bank).map(|class| class.display_name()).unwrap_or_default();
    let key = def.key.clone().unwrap_or_default();
    let filled = |text: &Option<String>| text.clone().filter(|text| !text.is_empty());
    let mut notes = vec![words.format("EMEVD_Code_Hover_Id", &[&key, &class])];
    notes.extend(filled(&def.japanese_name));
    notes.extend(filled(&def.confidence).map(|how| words.format("EMEVD_Code_Hover_Confidence", &[&how])));
    Hover {
        signature: signature(word, def) + if def.repeat_last_arg { " …" } else { "" },
        description: String::new(),
        params: def.args.iter().map(param).collect(),
        notes,
        unverified: matches!(def.confidence.as_deref(), Some("Borrowed" | "Inferred" | "Exe")),
    }
}

/// The argument with another value.
fn with<'a>(arg: &DecodedArg<'a>, value: i64) -> DecodedArg<'a> {
    // -1 stands for none, also without a sign
    let value = arg.def.arg_type.from_int(value).unwrap_or(match arg.value {
        ArgValue::U32(_) => ArgValue::U32(u32::MAX),
        value => value,
    });
    DecodedArg { value, ..arg.clone() }
}

struct Of<'a> {
    data: &'a EmevdData,
    file: &'a EventFile,
    content: &'a Content,
    words: &'a Localization,
    roles: Roles<'a>,
}

impl<'a> Of<'a> {
    fn find(&self) -> impl Fn(&'a EventFile, i64) -> Option<(&'a EventFile, &'a sb_scripts::emevd::Event)> {
        let data = self.data;
        move |file, id| data.resolve(file, id).map(|(file, event)| (file, event.event()))
    }

    /// What a value is where it is used in the end.
    fn describe(&self, of: &RoleUse<&'a EventFile>, passed: &DecodedArg) -> Option<String> {
        let arg = if of.path.is_empty() { of.arg.clone() } else { with(&of.arg, of.value(int_of(passed.value))) };
        self.roles.describe(&of.line, &arg)
    }

    fn value(&self, text: &str, line: &Line<'a>, arg: &DecodedArg<'a>) -> Option<Hover> {
        let words = self.words;
        let uses = uses(self.data.layouts(self.content), self.file, line, arg, &self.find());
        let mut described: Vec<String> = Vec::new();
        let mut notes = Vec::new();
        for of in &uses {
            let what = self.describe(of, arg).unwrap_or_else(|| self.roles.role_name(of.arg.def.role));
            if !described.contains(&what) {
                described.push(what);
            }
            if !of.path.is_empty() {
                let step = |step: &crate::emevd_core::RoleStep<&EventFile>| {
                    words.format("EMEVD_Code_Hover_Step", &[&step.event.id, &step.file.name, &step.slot.to_string()])
                };
                let chain = of.path.iter().map(step).collect::<Vec<_>>().join(" → ");
                let args: [String; 3] = [chain, of.line.name(), arg_name(&of.arg)];
                notes.push(words.format("EMEVD_Code_Hover_Passed", &[&args[0], &args[1], &args[2]]));
            }
        }
        // The event it goes to doesn't use it for anything that is known
        if uses.is_empty() && is_passed(line, arg) {
            let (file, event) = self.find()(self.file, line.starts()?)?;
            let first = line.args().iter().find(|arg| is_passed(line, arg))?.offset;
            let slot = Slot { source: (arg.offset - first) as i64, size: arg.def.arg_type.size() as i32 };
            let args = (event.id, slot.to_string());
            described.push(words.format("EMEVD_Code_Hover_Passed_Plain", &[&args.0, &file.name, &args.1]));
        }
        if described.is_empty() {
            return None;
        }
        self.shorten(&mut notes);
        Some(Hover {
            signature: words.format("EMEVD_Code_Hover_Value", &[&text, &arg_name(arg)]),
            description: described.join("\n\n"),
            notes,
            ..Hover::default()
        })
    }

    fn shorten(&self, notes: &mut Vec<String>) {
        if let Some(more) = notes.len().checked_sub(MOST).filter(|more| *more > 0) {
            notes.truncate(MOST);
            notes.push(self.words.format("EMEVD_Code_Hover_More", &[&more]));
        }
    }

    /// What the event uses a parameter as, and what the events of the file pass for it.
    fn slot(&self, word: &str, id: i64, slot: Slot) -> Option<Hover> {
        let words = self.words;
        let event = self.content.with_id(id)?.event();
        let layouts = self.data.layouts(self.content);
        let uses = slot_uses(layouts, self.file, event, slot, &self.find());
        let mut used: Vec<String> = Vec::new();
        for of in &uses {
            let args = [self.roles.role_name(of.arg.def.role), of.line.name(), arg_name(&of.arg)];
            let text = words.format("EMEVD_Code_Hover_Slot_Used", &[&args[0], &args[1], &args[2]]);
            if !used.contains(&text) {
                used.push(text);
            }
        }
        let used = match used.is_empty() {
            true => words.get("EMEVD_Code_Hover_Slot_Unused").to_owned(),
            false => used.join("\n"),
        };

        let is_here = self.find()(self.file, id).is_some_and(|(_, found)| std::ptr::eq(found, event));
        let mut notes = Vec::new();
        for caller in self.content.events().iter().map(|event| event.event()).filter(|_| is_here) {
            let script = Script::new(layouts, caller);
            for call in call_lines(&script, id).filter(|line| line.kind == BlockKind::Call) {
                let first = call.args().iter().find(|arg| is_passed(call, arg)).map(|arg| arg.offset as i64);
                let Some(passed) = first.and_then(|first| call.arg_at(first + slot.source)) else { continue };
                let value = match (call.param(passed.offset), uses.first()) {
                    (Some(param), _) => Slot { source: param.source_start_byte, size: param.byte_count }.to_string(),
                    (None, None) => id_of(passed.value).to_string(),
                    (None, Some(of)) => {
                        let value = of.value(int_of(passed.value));
                        let what = self.roles.describe(&of.line, &with(&of.arg, value));
                        what.map_or_else(|| value.to_string(), |what| format!("{value}: {what}"))
                    }
                };
                notes.push(words.format("EMEVD_Code_Hover_Caller", &[&caller.id, &value]));
            }
        }
        self.shorten(&mut notes);
        let about = words.format("EMEVD_Code_Hover_Slot_Desc", &[&slot.source, &slot.size]);
        Some(Hover {
            signature: words.format("EMEVD_Code_Hover_Slot", &[&word]),
            description: format!("{about}\n\n{used}"),
            notes,
            ..Hover::default()
        })
    }
}
