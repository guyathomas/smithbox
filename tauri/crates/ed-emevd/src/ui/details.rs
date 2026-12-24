//! What the properties show of an event or a line (`EmevdProperties.cs`), and the box that sets one value.

use sb_contract::{Project, Registry, Result};
use sb_scripts::emevd::{decode, ArgRole, ArgType, ArgValue, DecodedArg, RestBehaviorType};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::picker::{pick_of, Pick};
use super::roles::{RoleLink, Roles};
use super::script_view::{event_label, hex, slot_name, StartedEvent};
use crate::emevd_core::{
    arg_name, event_name, int_of, range_of, At, BlockKind, EmevdData, Line, OfEvent, Script, Slot,
};

pub(super) fn register(r: &mut Registry) {
    r.query("emevd/line", line);
    r.query("emevd/event/details", event);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfEmevdLine")]
pub struct OfLine {
    pub line: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdEventProperties")]
pub struct EventProperties {
    pub version: u32,
    pub event: u32,
    #[ts(type = "number")]
    pub id: i64,
    pub name: Option<String>,
    #[ts(type = "\"Default\" | \"Restart\" | \"End\" | \"Unknown3\"")]
    pub rest: RestBehaviorType,
    pub line_count: usize,
    pub parameters: Vec<ParameterInfo>,
}

/// What a parameter of the event writes over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdParameter")]
pub struct ParameterInfo {
    /// `X0_4`
    pub slot: String,
    /// The number of the line in the file.
    #[ts(type = "number")]
    pub index: i64,
    /// Null when there is no such line.
    pub line: Option<u32>,
    pub line_name: Option<String>,
    /// The byte of the line's arguments.
    #[ts(type = "number")]
    pub target: i64,
    /// Null when no argument begins there.
    pub arg: Option<String>,
}

fn event(project: &Project, args: OfEvent) -> Result<EventProperties> {
    let data = EmevdData::of(project)?;
    let at = data.find_event(args.event)?;
    let event = at.event.event();
    let script = data.script(at.content, event);
    let parameters = event.parameters.iter().map(|param| {
        let line = usize::try_from(param.instruction_index).ok().and_then(|line| script.lines.get(line));
        ParameterInfo {
            slot: slot_name(param),
            index: param.instruction_index,
            line: line.map(|line| at.event.lines()[line.index]),
            line_name: line.map(Line::name),
            target: param.target_start_byte,
            arg: line.and_then(|line| line.arg_at(param.target_start_byte)).map(arg_name),
        }
    });
    Ok(EventProperties {
        version: project.version(),
        event: at.event.uid,
        id: event.id,
        name: event_name(project, at.file, event).map(ToOwned::to_owned),
        rest: event.rest_behavior,
        line_count: event.instructions.len(),
        parameters: parameters.collect(),
    })
}

/// There are no `docs`, as names come from many editors.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdLineProperties")]
pub struct LineProperties {
    pub version: u32,
    pub line: u32,
    /// Its number in the event.
    pub index: usize,
    /// `2003[66]`
    pub key: String,
    pub kind: BlockKind,
    pub layer: Option<u32>,
    pub layout: Option<LayoutInfo>,
    /// Why no layout fits the bytes.
    pub problem: Option<String>,
    pub starts: Option<StartedEvent>,
    pub args: Vec<ArgProperties>,
    pub raw: String,
    /// The parameters that the event has.
    pub slots: Vec<SlotOfEvent>,
}

/// What is known of the instruction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdLayout")]
pub struct LayoutInfo {
    pub name: Option<String>,
    pub japanese_name: Option<String>,
    pub class: Option<String>,
    pub confidence: Option<String>,
    pub source: Option<String>,
    pub exe: Option<String>,
    pub name_source: Option<String>,
    /// How many of the game's lines are one.
    pub uses: i32,
    pub warnings: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdEventSlot")]
pub struct SlotOfEvent {
    #[ts(type = "number")]
    pub source: i64,
    pub size: i32,
    /// `X0_4`
    pub name: String,
}

impl From<&Slot> for SlotOfEvent {
    fn from(slot: &Slot) -> Self {
        Self { source: slot.source, size: slot.size, name: slot.to_string() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdArgProperties")]
pub struct ArgProperties {
    pub offset: usize,
    pub name: String,
    pub japanese_name: Option<String>,
    /// `u8`, `s32`, `f32`
    pub r#type: String,
    pub size: usize,
    /// Null for a decimal.
    pub range: Option<IntRange>,
    /// Null for a decimal that is infinite or no number.
    #[ts(type = "number | null")]
    pub value: f64,
    /// As it is typed, with all digits of a decimal.
    pub text: String,
    /// The key of the list that its values are from, when it has any. `emevd/catalog` has the list.
    pub r#enum: Option<String>,
    pub enum_name: Option<String>,
    /// The name of the value there.
    pub value_name: Option<String>,
    pub optional: bool,
    pub inferred: bool,
    #[ts(type = "\"None\" | \"Entity\" | \"EventFlag\" | \"Param\" | \"Text\" | \"MapId\" | \"MapPart\"")]
    pub role: ArgRole,
    pub role_name: Option<String>,
    pub role_source: Option<String>,
    /// What it refers to.
    pub refers: Option<String>,
    /// Why the game ignores the event flag that it is. The first line says it in short.
    pub warning: Option<String>,
    pub link: Option<RoleLink>,
    /// Of an event flag: the search in the talk scripts.
    pub talk_link: Option<RoleLink>,
    /// The list to pick a value from, for a role that has one.
    pub pick: Option<Pick>,
    /// The parameter of the event that sets it: `X0_4`.
    pub slot: Option<String>,
    /// The first byte of that parameter.
    #[ts(type = "number | null")]
    pub slot_source: Option<i64>,
    /// What a new parameter for it would be called.
    pub new_slot: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdIntRange")]
pub struct IntRange {
    #[ts(type = "number")]
    pub least: i64,
    #[ts(type = "number")]
    pub most: i64,
}

fn line(project: &Project, args: OfLine) -> Result<LineProperties> {
    let data = EmevdData::of(project)?;
    let at = data.find(args.line)?;
    let index = at.line.ok_or_else(|| sb_contract::AppError::invalid("That isn't a line"))?;
    let script = data.script(at.content, at.event.event());
    let line = &script.lines[index];
    let bytes = &line.instruction.arg_data;
    let class = data.catalog.classes.get(&line.instruction.bank);
    let big_endian = data.layouts(at.content).big_endian;
    let roles = Roles::new(project, at.file);
    let started = |id: i64| match data.resolve(at.file, id) {
        Some((file, event)) => StartedEvent {
            event: Some(event.uid),
            label: event_label(project, file, event.event()),
            file: (file.id != at.file.id).then(|| file.name.clone()),
        },
        None => StartedEvent { event: None, label: id.to_string(), file: None },
    };
    Ok(LineProperties {
        version: project.version(),
        line: args.line,
        index,
        key: line.key(),
        kind: line.kind,
        layer: line.instruction.layer,
        layout: line.def.map(|def| LayoutInfo {
            name: def.name.clone().filter(|name| !name.is_empty()),
            japanese_name: def.japanese_name.clone(),
            class: class.map(|class| class.display_name()),
            confidence: def.confidence.clone(),
            source: def.source.clone(),
            exe: def.exe.clone(),
            name_source: def.name_source.clone(),
            uses: def.uses,
            warnings: def.warnings.clone().filter(|warnings| !warnings.is_empty()),
        }),
        problem: line.def.and_then(|def| Some(decode(def, bytes, big_endian).err()?.to_string())),
        starts: line.starts().map(started),
        args: line.args().iter().map(|arg| arg_properties(project, &roles, &at, &script, line, arg)).collect(),
        raw: hex(bytes),
        slots: script.slots.iter().map(SlotOfEvent::from).collect(),
    })
}

fn arg_properties(
    project: &Project,
    roles: &Roles,
    at: &At,
    script: &Script,
    line: &Line,
    arg: &DecodedArg,
) -> ArgProperties {
    let def = arg.def;
    let of_enum = def.enum_key.as_deref().and_then(|key| script.layouts.catalog.find_enum(key));
    let param = line.param(arg.offset);
    let size = def.arg_type.size();
    let (value, text) = match arg.value {
        ArgValue::F32(value) => (f64::from(value), value.to_string()),
        // At most 32 bits
        value => (int_of(value) as f64, int_of(value).to_string()),
    };
    let range = (def.arg_type != ArgType::F32).then(|| range_of(def.arg_type));
    ArgProperties {
        offset: arg.offset,
        name: arg_name(arg),
        japanese_name: def.japanese_name.clone(),
        r#type: def.arg_type.name().to_owned(),
        size,
        range: range.map(|(least, most)| IntRange { least, most }),
        value,
        text,
        r#enum: of_enum.filter(|of| !of.values.is_empty()).map(|of| of.key.clone()),
        enum_name: of_enum.map(|of| of.display_name().to_owned()),
        value_name: of_enum.and_then(|of| of.value_name(int_of(arg.value))).map(ToOwned::to_owned),
        optional: def.optional,
        inferred: def.inferred,
        role: def.role,
        role_name: (def.role != ArgRole::None).then(|| roles.role_name(def.role)),
        role_source: def.role_source.clone(),
        refers: roles.describe(line, arg),
        warning: roles.flag_warning(line, arg),
        link: roles.link(line, arg),
        talk_link: roles.talk_link(line, arg),
        pick: pick_of(project, at.file, line, arg),
        slot: param.map(slot_name),
        slot_source: param.map(|param| param.source_start_byte),
        new_slot: script.next_slot(size as i32).to_string(),
    }
}
