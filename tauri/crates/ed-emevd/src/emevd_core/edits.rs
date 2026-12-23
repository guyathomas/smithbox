//! What the user does to events, worked out as steps (`GUI/EmevdStructureEditor.cs`, `GUI/EmevdEventCommands.cs`,
//! `GUI/EmevdArgEditor.cs`, without their windows). Each function gives `None` when there is nothing to do, and an error with
//! the reason in the user's language when the edit isn't possible.

use sb_contract::{AppError, Project, Result};
use sb_scripts::emevd::{ArgType, ArgValue, EmevdCatalog, Event, InstrDef, RestBehaviorType};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::actions::{EditEvents, EventEdit};
use super::control_flow::Flow;
use super::data::{Content, EmevdData, EventFile, Place as At};
use super::event_ops::{call_lines, copy_event, next_free_id};
use super::script::{range_of, Layouts, Script};
use super::structure::{Row, RowKind};
use super::structure_edit::{
    copy, finish_checked, place_of, unit_leads, ClipLine, ClipParam, EditResult, ListOf, Origin, Place, Refusal,
    TreeEdit,
};
use super::words;

/// Where new or moved lines go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "EmevdLinePlace")]
pub enum LinePlace {
    /// To the top of the event.
    Top,
    /// After the block of this line, with everything in it.
    After(u32),
    /// Where something is dropped on a row of the nested view: before its block, or to the end of the part that it closes.
    Row { kind: RowKind, line: u32 },
}

/// A value for an argument.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(rename = "EmevdNewValue")]
pub enum NewValue {
    /// Has to fit the argument's type.
    Int(#[ts(type = "number")] i64),
    Float(f32),
    /// Over whatever is there, also of an instruction that no layout decodes. The length stays: what is past the end is dropped.
    Bytes(Vec<u8>),
}

/// An event with some of its lines.
struct Chosen<'a> {
    data: &'a EmevdData,
    at: At<'a>,
    script: Script<'a>,
    /// In the order of the event.
    lines: Vec<usize>,
}

impl<'a> Chosen<'a> {
    fn event(data: &'a EmevdData, event: u32) -> Result<Self> {
        Ok(Self::at(data, data.find_event(event)?))
    }

    fn at(data: &'a EmevdData, at: At<'a>) -> Self {
        Self { data, at, script: data.script(at.content, at.event.event()), lines: Vec::new() }
    }

    /// Lines of one event.
    fn lines(data: &'a EmevdData, lines: &[u32]) -> Result<Self> {
        let first = lines.first().ok_or_else(|| AppError::invalid("No line was chosen"))?;
        let mut chosen = Self::at(data, data.find(*first)?);
        chosen.lines = lines.iter().map(|line| chosen.index(*line)).collect::<Result<_>>()?;
        chosen.lines.sort_unstable();
        chosen.lines.dedup();
        Ok(chosen)
    }

    fn index(&self, line: u32) -> Result<usize> {
        let at = self.data.find(line)?;
        let index = at.line.filter(|_| at.event.uid == self.at.event.uid);
        index.ok_or_else(|| AppError::invalid("The lines are of different events"))
    }

    fn uid(&self, line: usize) -> Option<u32> {
        self.at.event.lines().get(line).copied()
    }

    fn uids(&self) -> Vec<u32> {
        self.lines.iter().filter_map(|line| self.uid(*line)).collect()
    }

    fn place(&self, edit: &TreeEdit, place: LinePlace) -> Result<Option<Place>> {
        match place {
            LinePlace::Top => Ok(Some(Place { list: ListOf::EVENT, before: edit.tree.first().map(|node| node.line) })),
            LinePlace::Row { kind, line } => {
                Ok(place_of(&edit.tree, &Row { kind, line: self.index(line)?, ..Row::default() }))
            }
            LinePlace::After(_) => Err(AppError::invalid("Lines can't be moved after one")),
        }
    }
}

/// What is selected after a structural edit.
#[derive(Clone, Copy)]
enum Select {
    /// The chosen lines, wherever they are by then.
    Chosen,
    Added,
    /// The line that has the place of the first one.
    Next,
}

/// A structural edit of one event. It is worked out on a copy of the nested blocks and checked: one that would break lines that
/// were there is refused.
fn restructure(
    project: &Project,
    chosen: &Chosen,
    name: String,
    select: Select,
    change: impl FnOnce(&mut TreeEdit) -> Result<bool>,
) -> Result<Option<EditEvents>> {
    let mut edit = TreeEdit::new(&chosen.script);
    if !change(&mut edit)? {
        return Ok(None);
    }
    let find_event = |id| Some(chosen.data.resolve(chosen.at.file, id)?.1.event());
    let result = finish_checked(&edit, &find_event).map_err(|refusal| refused(project, &name, &refusal))?;

    let mut step = EventEdit::new(project)?;
    let event = chosen.at.event.uid;
    let lines = step.restructure(event, &result)?;
    let mut selected = match select {
        Select::Chosen => chosen.uids(),
        Select::Added => added(&result, &lines),
        Select::Next => {
            let first = chosen.lines.first().copied().unwrap_or_default();
            lines.get(first.min(lines.len().saturating_sub(1))).copied().into_iter().collect()
        }
    };
    if selected.is_empty() {
        selected.push(event);
    }
    let before = if chosen.lines.is_empty() { vec![event] } else { chosen.uids() };
    step.select(selected, before);
    Ok(step.finish(name))
}

fn added(result: &EditResult, lines: &[u32]) -> Vec<u32> {
    let new = result.lines.iter().zip(lines).filter(|(origin, _)| matches!(origin, Origin::New(_)));
    new.map(|(_, line)| *line).collect()
}

fn refused(project: &Project, name: &str, refusal: &Refusal) -> AppError {
    let words = words(project);
    let reasons = match refusal {
        Refusal::Overflow { line, count } => words.format("EMEVD_Edit_Skip_Overflow", &[line, count]),
        Refusal::Problems(kinds) => {
            let reasons: Vec<_> = kinds.iter().map(|kind| words.get(&kind.key()).to_owned()).collect();
            reasons.join("; ")
        }
    };
    AppError::refused(words.format("EMEVD_Edit_Refused", &[&name, &reasons]))
}

fn text(project: &Project, key: &str) -> String {
    words(project).get(key).to_owned()
}

/// Deletes lines, each with its whole block.
pub fn delete_lines(project: &Project, lines: &[u32]) -> Result<Option<EditEvents>> {
    let chosen = Chosen::lines(EmevdData::of(project)?, lines)?;
    restructure(project, &chosen, text(project, "EMEVD_Edit_Op_Delete"), Select::Next, |edit| {
        let leads = unit_leads(edit.script, &edit.tree, &chosen.lines);
        Ok(edit.delete(&leads))
    })
}

/// Puts a copy after each block.
pub fn duplicate_lines(project: &Project, lines: &[u32]) -> Result<Option<EditEvents>> {
    let chosen = Chosen::lines(EmevdData::of(project)?, lines)?;
    restructure(project, &chosen, text(project, "EMEVD_Edit_Op_Duplicate"), Select::Added, |edit| {
        let leads = unit_leads(edit.script, &edit.tree, &chosen.lines);
        Ok(edit.duplicate(&leads))
    })
}

/// Moves blocks up or down by one, or out of theirs. All or none.
pub fn step_lines(project: &Project, lines: &[u32], down: bool) -> Result<Option<EditEvents>> {
    let chosen = Chosen::lines(EmevdData::of(project)?, lines)?;
    let name = text(project, if down { "EMEVD_Edit_Op_Down" } else { "EMEVD_Edit_Op_Up" });
    restructure(project, &chosen, name, Select::Chosen, |edit| {
        let leads = unit_leads(edit.script, &edit.tree, &chosen.lines);
        Ok(edit.step_all(&leads, down))
    })
}

/// Moves blocks to a place in their event.
pub fn move_lines(project: &Project, lines: &[u32], place: LinePlace) -> Result<Option<EditEvents>> {
    let chosen = Chosen::lines(EmevdData::of(project)?, lines)?;
    restructure(project, &chosen, text(project, "EMEVD_Edit_Op_Move"), Select::Chosen, |edit| {
        let leads = unit_leads(edit.script, &edit.tree, &chosen.lines);
        let Some(place) = chosen.place(edit, place)? else { return Ok(false) };
        Ok(edit.move_to(&leads, place))
    })
}

/// Puts lines with their parameters into an event. `name` is how the history calls it: that of the pasted template, or else
/// [`paste`](paste_name) or [`insert`](insert_name).
pub fn insert_lines(
    project: &Project,
    event: u32,
    place: LinePlace,
    lines: Vec<ClipLine>,
    name: String,
) -> Result<Option<EditEvents>> {
    let mut chosen = Chosen::event(EmevdData::of(project)?, event)?;
    if lines.is_empty() {
        return Ok(None);
    }
    if let LinePlace::After(line) | LinePlace::Row { line, .. } = place {
        chosen.lines = vec![chosen.index(line)?];
    }
    restructure(project, &chosen, name, Select::Added, |edit| match place {
        LinePlace::Top | LinePlace::After(_) => Ok(edit.insert_after(chosen.lines.first().copied(), lines)),
        LinePlace::Row { .. } => {
            let place = chosen.place(edit, place)?;
            Ok(place.is_some_and(|place| edit.insert_at(place, lines)))
        }
    })
}

pub fn paste_name(project: &Project) -> String {
    text(project, "EMEVD_Edit_Op_Paste")
}

pub fn insert_name(project: &Project, def: &InstrDef) -> String {
    words(project).format("EMEVD_Edit_Op_Insert", &[&def.display_name()])
}

/// The layout of an instruction.
pub fn find_def(data: &EmevdData, bank: i32, id: i32) -> Result<&InstrDef> {
    let missing = || AppError::not_found(format!("The game has no instruction {}", super::key_of(bank, id)));
    data.catalog.find(bank, id).ok_or_else(missing)
}

/// Wraps blocks that are next to each other in a new skip or goto.
pub fn wrap_lines(project: &Project, lines: &[u32], bank: i32, id: i32) -> Result<Option<EditEvents>> {
    let data = EmevdData::of(project)?;
    let def = find_def(data, bank, id)?;
    let chosen = Chosen::lines(data, lines)?;
    let name = words(project).format("EMEVD_Edit_Op_Wrap", &[&def.display_name()]);
    restructure(project, &chosen, name, Select::Added, |edit| {
        let leads = unit_leads(edit.script, &edit.tree, &chosen.lines);
        match edit.wrap(&leads, def) {
            true => Ok(true),
            false => Err(AppError::refused(text(project, "EMEVD_Edit_Wrap_Failed"))),
        }
    })
}

/// The instructions that can wrap others, by bank and ID (`WrapDefs`).
pub fn wrap_defs(catalog: &EmevdCatalog, gotos: bool) -> Vec<&InstrDef> {
    let layouts = Layouts::new(catalog, false);
    let mut defs: Vec<_> = catalog.classes.values().flat_map(|class| class.instructions.values()).collect();
    defs.retain(|def| wraps_with(layouts, def) == Some(gotos));
    defs.sort_by_key(|def| (def.bank, def.id));
    defs
}

/// Whether an instruction can wrap others: with a goto (`true`) or a skip.
pub(super) fn wraps_with(layouts: Layouts, def: &InstrDef) -> Option<bool> {
    let (is_goto, offset) = match layouts.flow(def.bank, def.id) {
        Flow::Goto(offset) => (true, offset),
        Flow::Skip(offset) => (false, offset),
        _ => return None,
    };
    def.args.iter().any(|arg| !arg.optional && usize::try_from(arg.offset) == Ok(offset)).then_some(is_goto)
}

/// Lines with their blocks and parameters, to paste them.
pub fn copy_lines(project: &Project, lines: &[u32]) -> Result<Vec<ClipLine>> {
    let chosen = Chosen::lines(EmevdData::of(project)?, lines)?;
    let tree = super::decompile(&chosen.script);
    Ok(copy(&chosen.script, &tree, &unit_leads(&chosen.script, &tree, &chosen.lines)))
}

/// The bytes of a value for the argument at an offset of a line.
fn encode(project: &Project, data: &EmevdData, line: u32, offset: usize, value: &NewValue) -> Result<Vec<u8>> {
    if let NewValue::Bytes(bytes) = value {
        return Ok(bytes.clone());
    }
    let (layouts, arg_type) = type_at(data, line, offset)?;
    let encoded = match (value, arg_type) {
        (NewValue::Int(value), ArgType::F32) => Some(ArgValue::F32(*value as f32)),
        (NewValue::Int(value), of) => of.from_int(*value),
        (NewValue::Float(value), ArgType::F32) if value.is_finite() => Some(ArgValue::F32(*value)),
        _ => None,
    };
    let encoded = encoded.ok_or_else(|| {
        let value = match value {
            NewValue::Int(value) => value.to_string(),
            NewValue::Float(value) => value.to_string(),
            NewValue::Bytes(_) => String::new(),
        };
        let (least, most) = range_of(arg_type);
        AppError::invalid(words(project).format("EMEVD_Edit_Out_Of_Range", &[&value, &least, &most]))
    })?;
    Ok(layouts.encode(encoded))
}

fn type_at(data: &EmevdData, line: u32, offset: usize) -> Result<(Layouts<'_>, ArgType)> {
    let at = data.find(line)?;
    let script = data.script(at.content, at.event.event());
    let arg = at.line.and_then(|line| script.lines.get(line)?.arg_at(offset as i64));
    let arg = arg.ok_or_else(|| AppError::invalid(format!("The line has no argument at byte {offset}")))?;
    Ok((data.layouts(at.content), arg.def.arg_type))
}

/// Sets arguments of any lines, in one step.
pub fn set_args(project: &Project, changes: &[(u32, usize, NewValue)], name: String) -> Result<Option<EditEvents>> {
    let mut step = EventEdit::new(project)?;
    for (line, offset, value) in changes {
        let bytes = encode(project, step.data(), *line, *offset, value)?;
        step.set_args(*line, *offset, &bytes)?;
    }
    Ok(step.finish(name))
}

/// Has an argument written by a slot of the event's parameters, named by its first byte, or takes that away. The slot has the size
/// of the argument. A new one comes from [`new_slot`].
pub fn set_slot(
    project: &Project,
    line: u32,
    offset: usize,
    source: Option<i64>,
    name: String,
) -> Result<Option<EditEvents>> {
    let mut step = EventEdit::new(project)?;
    let at = step.data().find(line)?;
    let index = at.line.ok_or_else(|| AppError::invalid("That isn't a line"))? as i64;
    let params = &at.event.event().parameters;
    let target = offset as i64;
    let current = params.iter().rfind(|param| (param.instruction_index, param.target_start_byte) == (index, target));
    let param = match source {
        None if current.is_none() => return Ok(None),
        None => None,
        Some(source) => {
            let size = type_at(step.data(), line, offset)?.1.size() as i32;
            if current.is_some_and(|current| (current.source_start_byte, current.byte_count) == (source, size)) {
                return Ok(None);
            }
            // The older games have 32 bits for it, so that any other number would be saved as one that wasn't shown
            if !(0..=i64::from(i32::MAX)).contains(&source) {
                return Err(AppError::invalid(format!("An event has no parameter at byte {source}")));
            }
            // Later games number them from 1. It does nothing that is known
            let next = || match params.iter().any(|param| param.unk_id != 0) {
                true => params.iter().map(|param| param.unk_id).max().unwrap_or_default().saturating_add(1),
                false => 0,
            };
            Some(ClipParam { target, source, size, unk_id: current.map_or_else(next, |current| current.unk_id) })
        }
    };
    step.set_parameter(line, target, param)?;
    Ok(step.finish(name))
}

/// Fails with the reason when an event can't have an ID: it isn't one, or another event of the file has it.
pub fn check_id(project: &Project, file: &EventFile, event: Option<u32>, id: i64) -> Result<()> {
    if u32::try_from(id).is_err() {
        return Err(AppError::invalid(text(project, "EMEVD_Event_Id_Invalid")));
    }
    match file.with_id(id).filter(|taken| Some(taken.uid) != event) {
        Some(_) => Err(AppError::invalid(words(project).format("EMEVD_Event_Id_Taken", &[&id]))),
        None => Ok(()),
    }
}

fn free_id(content: &Content, start: i64) -> i64 {
    next_free_id(content.events().iter().map(|event| event.event().id), start)
}

/// An ID that no event of the file has: the next one after an event's, or the first from 0 on.
pub fn suggested_id(content: &Content, after: Option<&Event>) -> i64 {
    free_id(content, after.map_or(0, |event| event.id.saturating_add(1)))
}

/// A new event without lines, after another one or at the end. Without an ID it gets the [`suggested_id`].
pub fn add_event(
    project: &Project,
    file: u32,
    after: Option<u32>,
    id: Option<i64>,
    rest: RestBehaviorType,
) -> Result<Option<EditEvents>> {
    let mut step = EventEdit::new(project)?;
    let of = step.data().file(file)?;
    let content = of.read()?;
    let after = after.map(|after| step.data().find(after)).transpose()?.filter(|after| after.file.id == file);
    let id = id.unwrap_or_else(|| suggested_id(content, after.map(|after| after.event.event())));
    check_id(project, of, None, id)?;
    let end = content.events().len();
    let at = after.and_then(|after| content.place(after.event.uid)).map_or(end, |place| place + 1);
    let event = step.insert_event(file, at, Event::new(id, rest))?;
    step.select(vec![event], after.map(|after| after.event.uid).into_iter().collect());
    Ok(step.finish(text(project, "EMEVD_Event_New")))
}

/// A copy of an event with the next free ID, right after it. The answer has both IDs.
pub fn duplicate_event(project: &Project, event: u32) -> Result<Option<(EditEvents, i64, i64)>> {
    let mut step = EventEdit::new(project)?;
    let source = step.data().find_event(event)?;
    let event = source.event.event();
    let id = suggested_id(source.content, Some(event));
    check_id(project, source.file, None, id)?;
    let at = source.content.place(source.event.uid).map_or(0, |place| place + 1);
    let copied = step.insert_event(source.file.id, at, copy_event(event, id))?;
    step.select(vec![copied], vec![source.event.uid]);
    Ok(step.finish(text(project, "EMEVD_Event_Duplicate")).map(|step| (step, event.id, id)))
}

/// Deletes an event. Lines that start it stay: see [`calls_to`].
pub fn delete_event(project: &Project, event: u32) -> Result<Option<EditEvents>> {
    let mut step = EventEdit::new(project)?;
    let at = step.data().find_event(event)?;
    let events = at.content.events();
    let place = at.content.place(at.event.uid).unwrap_or_default();
    let next = events.get(place + 1).or_else(|| events.get(place.checked_sub(1)?));
    step.remove_event(at.event.uid)?;
    step.select(next.map(|next| next.uid).into_iter().collect(), vec![at.event.uid]);
    Ok(step.finish(text(project, "EMEVD_Event_Delete")))
}

/// The lines of a file that start an event by its ID, with the offset of the ID. Those that get it from a parameter don't count.
pub fn calls_to(data: &EmevdData, content: &Content, id: i64) -> Vec<(u32, usize)> {
    let mut calls = Vec::new();
    for event in content.events() {
        let script = data.script(content, event.event());
        let found =
            call_lines(&script, id).filter_map(|line| Some((*event.lines().get(line.index)?, line.flow_offset?)));
        calls.extend(found);
    }
    calls
}

/// Gives an event another ID, and with `update_calls` also the lines of its file that start it.
pub fn set_event_id(project: &Project, event: u32, id: i64, update_calls: bool) -> Result<Option<EditEvents>> {
    let mut step = EventEdit::new(project)?;
    let at = step.data().find_event(event)?;
    let old = at.event.event().id;
    if old == id {
        return Ok(None);
    }
    check_id(project, at.file, Some(at.event.uid), id)?;
    step.set_id(at.event.uid, id)?;
    if update_calls {
        for (line, offset) in calls_to(step.data(), at.content, old) {
            let (layouts, of) = type_at(step.data(), line, offset)?;
            if let Some(value) = of.from_int(id) {
                step.set_args(line, offset, &layouts.encode(value))?;
            }
        }
    }
    step.select(vec![at.event.uid], vec![at.event.uid]);
    Ok(step.finish(text(project, "EMEVD_Event_Change_Id")))
}

pub fn set_rest_behavior(
    project: &Project,
    events: &[u32],
    rest: RestBehaviorType,
    name: String,
) -> Result<Option<EditEvents>> {
    let mut step = EventEdit::new(project)?;
    for event in events {
        step.set_rest_behavior(*event, rest)?;
    }
    Ok(step.finish(name))
}

/// A new slot for an argument, after all others of its event.
pub fn new_slot(project: &Project, line: u32, offset: usize) -> Result<super::Slot> {
    let data = EmevdData::of(project)?;
    let size = type_at(data, line, offset)?.1.size() as i32;
    let at = data.find(line)?;
    Ok(data.script(at.content, at.event.event()).next_slot(size))
}
