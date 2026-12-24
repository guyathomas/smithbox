//! Lists of what a value can refer to, to pick from instead of typing an ID (`EmevdRolePicker.cs`).

use std::collections::BTreeMap;

use ed_param::bank::ParamBanks;
use ed_text::text_core::{texts_of_role, TextBanks};
use sb_contract::{AppError, Changes, Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_core::reference_helpers::{Choices, PickChoice};
use sb_maps::read::maps;
use sb_project::project_model::{AliasType, ProjectModel};
use sb_scripts::emevd::{ArgRole, ArgType, DecodedArg};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::roles::{map_name, map_of, one_line};
use super::views::EmevdViews;
use super::{words, OfView};
use crate::emevd_core::edits::{self, NewValue};
use crate::emevd_core::{flag_target, id_of, map_parts, run, EmevdData, EventFile, FlagTarget, Line};

pub(super) fn register(r: &mut Registry) {
    r.query("emevd/choices", choices);
    r.edit("emevd/pick", pick);
    // Reads what the Map Editor has, for the names of entities and their list
    r.task("emevd/view/read-map", |cx: sb_contract::TaskContext, args: OfView| super::roles::read_map(&cx, args.view));
}

/// The list that a value can be picked from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdPick")]
pub struct Pick {
    /// Such as the name of the param.
    pub title: String,
    /// Why there is no list, as long as the editor that has it hasn't loaded it.
    pub unavailable: Option<String>,
    /// The map to open in the Map Editor for it.
    pub load_map: Option<String>,
    /// Which entry the value is.
    #[ts(type = "number")]
    pub current: i64,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "EmevdChoicesOf")]
pub struct ChoicesOfArg {
    pub line: u32,
    pub offset: usize,
    pub search: String,
    pub exact: bool,
    /// The first one that is wanted, and how many.
    pub first: u32,
    pub count: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "PickEmevdValue")]
pub struct PickValue {
    pub view: u32,
    pub line: u32,
    pub offset: usize,
    #[ts(type = "number")]
    pub value: i64,
}

fn can_pick(line: &Line, arg: &DecodedArg) -> bool {
    arg.def.role != ArgRole::None
        && arg.def.arg_type != ArgType::F32
        && line.param(arg.offset).is_none()
        // Elden Ring: the event's own ID, or an offset from its flag
        && !(arg.def.role == ArgRole::EventFlag && matches!(flag_target(line), FlagTarget::Id(1 | 2)))
}

/// `None` for a value that isn't picked from a list.
pub(super) fn pick_of(project: &Project, file: &EventFile, line: &Line, arg: &DecodedArg) -> Option<Pick> {
    if !can_pick(line, arg) {
        return None;
    }
    let words = words(project);
    let is_there = is_available(project, file, line, arg);
    let kind = arg.def.role_type.as_deref().unwrap_or("-");
    let mut load_map = None;
    let (title, unavailable) = match arg.def.role {
        ArgRole::Param => {
            let param = line.param_name(arg).unwrap_or("-");
            (param.to_owned(), words.format("EMEVD_Picker_No_Param", &[&param]))
        }
        ArgRole::Text => (kind.to_owned(), words.format("EMEVD_Picker_No_Text", &[&kind])),
        ArgRole::Entity => match map_of(file) {
            Some(map) => {
                load_map = Some(map.to_owned());
                (map.to_owned(), words.format("EMEVD_Picker_Map_Not_Loaded", &[&map]))
            }
            None => (String::new(), words.get("EMEVD_Picker_No_Map_File").to_owned()),
        },
        ArgRole::EventFlag => {
            (words.get("EMEVD_Picker_Flags_Title").to_owned(), words.get("EMEVD_Picker_No_Flags").to_owned())
        }
        ArgRole::MapId | ArgRole::MapPart | ArgRole::None => {
            (words.get("EMEVD_Picker_Maps_Title").to_owned(), words.get("EMEVD_Picker_No_Maps").to_owned())
        }
    };
    let has_maps = project.parts.get::<ProjectModel>().is_ok_and(|model| model.descriptor.enable_map_editor);
    let current = match arg.def.role {
        ArgRole::MapPart => map_name(line, arg).and_then(|map| map_value(&map)).unwrap_or(-1),
        _ => id_of(arg.value),
    };
    Some(Pick {
        title,
        unavailable: (!is_there).then_some(unavailable),
        load_map: load_map.filter(|_| !is_there && has_maps),
        current,
    })
}

fn is_available(project: &Project, file: &EventFile, line: &Line, arg: &DecodedArg) -> bool {
    let model = project.parts.get::<ProjectModel>();
    match arg.def.role {
        ArgRole::Param => {
            let banks = project.parts.get::<ParamBanks>();
            line.param_name(arg).is_some_and(|param| banks.is_ok_and(|banks| banks.primary.get(param).is_some()))
        }
        ArgRole::Text => arg.def.role_type.is_some() && project.parts.get::<TextBanks>().is_ok(),
        ArgRole::Entity => {
            let views = project.parts.get::<EmevdViews>();
            map_of(file).is_some_and(|map| views.is_ok_and(|views| views.map_names.entities(map).is_some()))
        }
        ArgRole::EventFlag => model.is_ok_and(|model| !model.aliases.list(AliasType::EventFlags).is_empty()),
        ArgRole::MapId | ArgRole::MapPart => model.is_ok_and(|model| !maps(model).is_empty()),
        ArgRole::None => false,
    }
}

/// `mAA_BB_CC_DD` as the number AABBCCDD.
fn map_value(map: &str) -> Option<i64> {
    map_parts(map).map(|parts| parts.iter().fold(0, |value, part| value * 100 + part))
}

/// All entries, whatever the argument can hold.
fn entries(project: &Project, file: &EventFile, line: &Line, arg: &DecodedArg) -> Result<Vec<(i64, String)>> {
    let model = project.parts.get::<ProjectModel>()?;
    let mut found = BTreeMap::new();
    match arg.def.role {
        ArgRole::Param => {
            let doc = line.param_name(arg).and_then(|param| project.parts.get::<ParamBanks>().ok()?.primary.get(param));
            // In the order of the param, with each of several rows that have an ID
            let rows = doc.iter().flat_map(|doc| doc.param().rows());
            return Ok(rows.map(|row| (row.id.into(), row.name.clone().unwrap_or_default())).collect());
        }
        ArgRole::Text => {
            for text in texts_of_role(project, arg.def.role_type.as_deref().unwrap_or_default()) {
                found.insert(text.id().into(), cut(text.text().unwrap_or_default()));
            }
        }
        ArgRole::Entity => {
            let views = project.parts.get::<EmevdViews>()?;
            let entities = map_of(file).and_then(|map| views.map_names.entities(map)).unwrap_or_default();
            return Ok(entities
                .iter()
                .map(|entity| (entity.id, format!("{} [{}]", entity.name, entity.kind)))
                .collect());
        }
        ArgRole::EventFlag => {
            for flag in model.aliases.list(AliasType::EventFlags) {
                if let Ok(id) = flag.id.trim().parse() {
                    found.entry(id).or_insert_with(|| flag.name.clone());
                }
            }
        }
        ArgRole::MapId | ArgRole::MapPart => {
            for map in maps(model) {
                let Some(value) = map_value(&map.name) else { continue };
                let name = match Some(&map.alias).filter(|alias| !alias.is_empty()) {
                    Some(alias) => format!("{} {alias}", map.name),
                    None => map.name,
                };
                found.entry(value).or_insert(name);
            }
        }
        ArgRole::None => {}
    }
    Ok(found.into_iter().collect())
}

/// One line of at most 80 characters.
fn cut(text: &str) -> String {
    let line = one_line(text);
    match line.chars().count() > 80 {
        true => line.chars().take(77).chain("...".chars()).collect(),
        false => line,
    }
}

/// What to write for an entry: one value, or for a map in several arguments all of them. `None` when one can't hold its part.
fn changes(line: &Line, arg: &DecodedArg, value: i64) -> Option<Vec<(usize, i64)>> {
    if arg.def.role != ArgRole::MapPart {
        return arg.def.arg_type.from_int(value).map(|_| vec![(arg.offset, value)]);
    }
    let parts = line.args().iter().filter(|arg| arg.def.role == ArgRole::MapPart);
    let part = |arg: &DecodedArg| {
        let by = match arg.def.role_type.as_deref() {
            Some("Area") => 1_000_000,
            Some("Block") => 10_000,
            Some("Region") => 100,
            Some("Index") => 1,
            _ => return None,
        };
        // What a parameter sets stays as it is
        line.param(arg.offset).is_none().then_some((arg.offset, arg.def.arg_type, value / by % 100))
    };
    let parts = parts.filter_map(part);
    parts.map(|(offset, of, value)| of.from_int(value).map(|_| (offset, value))).collect()
}

fn with_arg<T>(
    project: &Project,
    line: u32,
    offset: usize,
    then: impl FnOnce(&EventFile, &Line, &DecodedArg) -> Result<T>,
) -> Result<T> {
    let data = EmevdData::of(project)?;
    let at = data.find(line)?;
    let script = data.script(at.content, at.event.event());
    let line = at.line.map(|line| &script.lines[line]);
    let found = line.and_then(|line| Some((line, line.arg_at(offset as i64)?)));
    let (line, arg) = found
        .filter(|(line, arg)| can_pick(line, arg))
        .ok_or_else(|| AppError::invalid(format!("There is nothing to pick from for the argument at byte {offset}")))?;
    then(at.file, line, arg)
}

/// Those that the argument can hold.
fn choices(project: &Project, args: ChoicesOfArg) -> Result<Choices> {
    with_arg(project, args.line, args.offset, |file, line, arg| {
        if let Some(reason) = pick_of(project, file, line, arg).and_then(|pick| pick.unavailable) {
            return Err(AppError::refused(reason));
        }
        let filter = Filter::parse(&args.search, args.exact);
        let all = entries(project, file, line, arg)?;
        let is_listed = |(id, name): &&(i64, String)| {
            filter.matches(&Candidate::new(name).alias(&id.to_string())) && changes(line, arg, *id).is_some()
        };
        let found: Vec<_> = all.iter().filter(is_listed).collect();
        let part = found.iter().skip(args.first as usize).take(args.count as usize);
        let choice = |(id, name): &&(i64, String)| PickChoice {
            value: id.to_string(),
            label: if name.is_empty() { id.to_string() } else { format!("{id}: {name}") },
            help: String::new(),
        };
        Ok(Choices { choices: part.map(choice).collect(), count: found.len() as u32 })
    })
}

fn pick(project: &mut Project, args: PickValue) -> Result<Option<Changes>> {
    run(project, args.view, |project| {
        let written = with_arg(project, args.line, args.offset, |_, line, arg| {
            // The edit says what is wrong with a value that doesn't fit
            Ok(changes(line, arg, args.value).unwrap_or_else(|| vec![(arg.offset, args.value)]))
        })?;
        let written: Vec<_> =
            written.into_iter().map(|(offset, value)| (args.line, offset, NewValue::Int(value))).collect();
        edits::set_args(project, &written, words(project).get("EMEVD_History_Edit_Argument").to_owned())
    })
}
