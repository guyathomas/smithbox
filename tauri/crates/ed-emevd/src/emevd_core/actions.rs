//! The edits of event files (`Actions/*.cs`). One action does them all: it is a list of small changes, so that a step can be an
//! argument, a moved block, a new event, or a merge of several files.
//!
//! Every view has a history of its own, so an undo or redo can find something changed or removed by another view. As in C#, it
//! never fails for that, or nobody could get to the steps before it: it sets what it has to set, also in an event or a line that is
//! taken out, and leaves out what isn't possible.

mod merge;

use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result, Reveal};
use sb_edit::Edit;
use sb_scripts::emevd::{Event, Instruction, Parameter, RestBehaviorType};

use super::data::{EmevdData, EventDoc, OldLines};
use super::loading::EDITOR;
use super::structure_edit::{ClipParam, EditResult, Origin};

/// One of the changes of a step. Lines and events are named by their ids, so it finds them wherever they are by then.
#[derive(Debug, Clone)]
enum Op {
    Properties {
        file: u32,
        links: Vec<i64>,
        strings: Vec<u8>,
    },
    EmptyOffset {
        event: u32,
        offset: i64,
    },
    Args {
        line: u32,
        offset: usize,
        bytes: Vec<u8>,
    },
    /// Sets the parameter that writes the argument at `target`, or takes it away. One that was taken away comes back at a place
    /// among the event's parameters.
    Param {
        line: u32,
        target: i64,
        param: Option<ClipParam>,
        at: Option<usize>,
    },
    Id {
        event: u32,
        id: i64,
    },
    Rest {
        event: u32,
        rest: RestBehaviorType,
    },
    Lines {
        event: u32,
        lines: Vec<u32>,
        parameters: Vec<Parameter>,
    },
    Insert {
        event: u32,
        at: usize,
    },
    Remove {
        event: u32,
    },
    /// All events of a file.
    Events {
        file: u32,
        events: Vec<u32>,
    },
}

impl EmevdData {
    /// Does a change and gives the one that takes it back. `None`, with nothing changed, when it isn't possible.
    fn run(&mut self, op: &Op) -> Option<Op> {
        Some(match op {
            Op::Properties { file, links, strings } => {
                let head = &mut self.file_mut(*file)?.content.as_mut()?.head;
                let links = std::mem::replace(&mut head.linked_file_offsets, links.clone());
                let strings = std::mem::replace(&mut head.string_data, strings.clone());
                Op::Properties { file: *file, links, strings }
            }
            Op::EmptyOffset { event, offset } => {
                let doc = self.owner_mut(*event)?.1.event_mut(*event)?;
                let offset = std::mem::replace(&mut Arc::make_mut(&mut doc.event).empty_parameters_offset, *offset);
                Op::EmptyOffset { event: *event, offset }
            }
            Op::Args { line, offset, bytes } => {
                let (event, content) = self.owner_mut(*line)?;
                let args = &mut content.instruction_mut(event, *line)?.arg_data;
                let place = args.get_mut(*offset..offset.checked_add(bytes.len())?)?;
                let old = place.to_vec();
                place.copy_from_slice(bytes);
                Op::Args { line: *line, offset: *offset, bytes: old }
            }
            Op::Param { line, target, param, at } => {
                let (event, content) = self.owner_mut(*line)?;
                let doc = content.event_mut(event)?;
                let index = doc.lines.iter().position(|other| other == line)?;
                let (old, at) = set_param(&mut Arc::make_mut(&mut doc.event).parameters, index, *target, *param, *at)?;
                Op::Param { line: *line, target: *target, param: old, at }
            }
            Op::Id { event, id } => {
                let doc = self.owner_mut(*event)?.1.event_mut(*event)?;
                let old = std::mem::replace(&mut Arc::make_mut(&mut doc.event).id, *id);
                Op::Id { event: *event, id: old }
            }
            Op::Rest { event, rest } => {
                let doc = self.owner_mut(*event)?.1.event_mut(*event)?;
                let old = std::mem::replace(&mut Arc::make_mut(&mut doc.event).rest_behavior, *rest);
                Op::Rest { event: *event, rest: old }
            }
            Op::Lines { event, lines, parameters } => {
                let OldLines { lines, parameters } = self.owner_mut(*event)?.1.set_lines(*event, lines, parameters)?;
                Op::Lines { event: *event, lines, parameters }
            }
            Op::Insert { event, at } => {
                self.owner_mut(*event)?.1.insert_event(*event, *at).then_some(())?;
                Op::Remove { event: *event }
            }
            Op::Remove { event } => {
                let at = self.owner_mut(*event)?.1.remove_event(*event)?;
                Op::Insert { event: *event, at }
            }
            Op::Events { file, events } => {
                let old = self.file_mut(*file)?.content.as_mut()?.set_events(events);
                Op::Events { file: *file, events: old }
            }
        })
    }
}

/// Sets the parameter that writes an argument of the line at `index`. Of several for the same argument it is the last, which counts.
/// The answer is the old one, and where it was if it is gone.
fn set_param(
    params: &mut Vec<Parameter>,
    index: usize,
    target: i64,
    param: Option<ClipParam>,
    at: Option<usize>,
) -> Option<(Option<ClipParam>, Option<usize>)> {
    let line = index as i64;
    let found = params.iter().rposition(|one| (one.instruction_index, one.target_start_byte) == (line, target));
    let found = found.filter(|_| at.is_none());
    match (param, found) {
        (Some(new), Some(place)) => {
            let old = std::mem::replace(&mut params[place], ClipParam { target, ..new }.at(index));
            Some((Some(ClipParam::of(&old)), None))
        }
        (None, Some(place)) => Some((Some(ClipParam::of(&params.remove(place))), Some(place))),
        (Some(new), None) => {
            // In the order that the games' files have
            let is_after = |one: &Parameter| (one.instruction_index, one.target_start_byte) > (line, target);
            let place = at.or_else(|| params.iter().position(is_after)).unwrap_or(params.len()).min(params.len());
            params.insert(place, ClipParam { target, ..new }.at(index));
            Some((None, None))
        }
        (None, None) => None,
    }
}

/// A line for [`EventEdit::set_lines`].
#[derive(Debug, Clone)]
pub enum LineSource {
    /// One of the event's.
    Old(u32),
    New(Instruction),
}

/// An event for [`EventEdit::set_events`].
#[derive(Debug, Clone)]
pub enum EventSource {
    /// One of the file's.
    Old(u32),
    New(Event),
}

/// A step in the making. Each method notes a change that comes after those before it, and leaves out one that changes nothing.
/// They fail when what they are about isn't there; the edit is of no use then.
pub struct EventEdit<'a> {
    project: &'a Project,
    data: &'a EmevdData,
    ops: Vec<Op>,
    new_events: Vec<(u32, EventDoc)>,
    new_lines: Vec<(u32, u32, Vec<Instruction>)>,
    files: Vec<u32>,
    touched: Vec<u32>,
    seen: HashSet<u32>,
    before: Vec<u32>,
    after: Vec<u32>,
}

impl<'a> EventEdit<'a> {
    pub fn new(project: &'a Project) -> Result<Self> {
        Ok(Self {
            project,
            data: EmevdData::of(project)?,
            ops: Vec::new(),
            new_events: Vec::new(),
            new_lines: Vec::new(),
            files: Vec::new(),
            touched: Vec::new(),
            seen: HashSet::new(),
            before: Vec::new(),
            after: Vec::new(),
        })
    }

    pub fn data(&self) -> &'a EmevdData {
        self.data
    }

    /// Whether nothing was changed so far.
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// Notes a change of `ids`, the first of which is what it is about. `is_same` tells whether that is as it was in the file; that
    /// counts only while the edit hasn't touched it.
    fn note(&mut self, file: u32, ids: &[u32], is_same: bool, op: Op) {
        if is_same && ids.first().is_none_or(|id| !self.seen.contains(id)) {
            return;
        }
        if !self.files.contains(&file) {
            self.files.push(file);
        }
        for id in ids {
            if self.seen.insert(*id) {
                self.touched.push(*id);
            }
        }
        self.ops.push(op);
    }

    /// Writes bytes over a line's arguments (`EmevdArgChange.cs`). Those past the end are dropped.
    pub fn set_args(&mut self, line: u32, offset: usize, bytes: &[u8]) -> Result<()> {
        let place = self.data.find(line)?;
        let index = place.line.ok_or_else(no_line)?;
        let args = &place.event.event().instructions[index].arg_data;
        let Some(room) = args.get(offset..) else { return Ok(()) };
        let bytes = &bytes[..bytes.len().min(room.len())];
        let is_same = room.starts_with(bytes);
        self.note(place.file.id, &[line], is_same, Op::Args { line, offset, bytes: bytes.to_vec() });
        Ok(())
    }

    /// Sets the parameter that writes the argument at `target` over what the file has there, or takes it away
    /// (`EmevdParamChange.cs`).
    pub fn set_parameter(&mut self, line: u32, target: i64, param: Option<ClipParam>) -> Result<()> {
        let place = self.data.find(line)?;
        let index = place.line.ok_or_else(no_line)? as i64;
        let params = &place.event.event().parameters;
        let old = params.iter().rfind(|one| (one.instruction_index, one.target_start_byte) == (index, target));
        let param = param.map(|param| ClipParam { target, ..param });
        let is_same = old.map(ClipParam::of) == param;
        self.note(place.file.id, &[line, place.event.uid], is_same, Op::Param { line, target, param, at: None });
        Ok(())
    }

    /// Whether the ID is free isn't checked: see [`check_id`](super::check_id).
    pub fn set_id(&mut self, event: u32, id: i64) -> Result<()> {
        let place = self.data.find_event(event)?;
        self.note(place.file.id, &[event], place.event.event().id == id, Op::Id { event, id });
        Ok(())
    }

    pub fn set_rest_behavior(&mut self, event: u32, rest: RestBehaviorType) -> Result<()> {
        let place = self.data.find_event(event)?;
        self.note(place.file.id, &[event], place.event.event().rest_behavior == rest, Op::Rest { event, rest });
        Ok(())
    }

    /// Makes these the lines of an event, with these parameters. The answer is their ids.
    pub fn set_lines(&mut self, event: u32, lines: Vec<LineSource>, parameters: Vec<Parameter>) -> Result<Vec<u32>> {
        let place = self.data.find_event(event)?;
        let (file, doc) = (place.file.id, place.event);
        let count = lines.iter().filter(|line| matches!(line, LineSource::New(_))).count();
        let ids = self.project.ids(to_u32(count)?);
        let (first, mut free) = (ids.start, ids);
        let mut new = Vec::with_capacity(count);
        let mut uids = Vec::with_capacity(lines.len());
        for line in lines {
            uids.push(match line {
                LineSource::Old(line) => line,
                LineSource::New(instruction) => {
                    new.push(instruction);
                    free.next().ok_or_else(|| AppError::internal("There are too few ids"))?
                }
            });
        }
        let mut wanted = HashSet::with_capacity(uids.len());
        let known: HashSet<u32> = doc.lines().iter().copied().chain(first..first + to_u32(count)?).collect();
        if !uids.iter().all(|line| known.contains(line) && wanted.insert(*line)) {
            return Err(no_line());
        }
        let is_same = uids == doc.lines() && parameters == doc.event().parameters;
        let gone = doc.lines().iter().filter(|line| !wanted.contains(line));
        let touched: Vec<u32> = [event].into_iter().chain(first..first + to_u32(count)?).chain(gone.copied()).collect();
        if !new.is_empty() {
            self.new_lines.push((event, first, new));
        }
        self.note(file, &touched, is_same, Op::Lines { event, lines: uids.clone(), parameters });
        Ok(uids)
    }

    /// What a structural edit worked out (`EmevdStructureChange.cs`). The answer is the ids of the lines.
    pub fn restructure(&mut self, event: u32, result: &EditResult) -> Result<Vec<u32>> {
        let old = self.data.find_event(event)?.event.lines();
        let old = |index: usize| old.get(index).copied().ok_or_else(no_line);
        let source = |(origin, instruction): (&Origin, &Instruction)| match origin {
            Origin::Old(index) => Ok(LineSource::Old(old(*index)?)),
            Origin::New(_) => Ok(LineSource::New(instruction.clone())),
        };
        let lines = result.lines.iter().zip(&result.instructions).map(source).collect::<Result<_>>()?;
        let lines = self.set_lines(event, lines, result.parameters.clone())?;
        for patch in &result.patches {
            self.set_args(old(patch.line)?, patch.offset, &patch.bytes)?;
        }
        Ok(lines)
    }

    fn add(&mut self, file: u32, event: Event) -> Result<u32> {
        let ids = self.project.ids(to_u32(event.instructions.len() + 1)?);
        let uid = ids.start;
        let doc = EventDoc { uid, event: Arc::new(event), lines: (uid + 1..ids.end).collect() };
        self.new_events.push((file, doc));
        Ok(uid)
    }

    /// Puts a new event into a file (`EmevdEventListChange.cs`), at the end when `at` is past it. The answer is its id.
    pub fn insert_event(&mut self, file: u32, at: usize, event: Event) -> Result<u32> {
        self.data.file(file)?.read()?;
        let event = self.add(file, event)?;
        self.note(file, &[event, file], false, Op::Insert { event, at });
        Ok(event)
    }

    pub fn remove_event(&mut self, event: u32) -> Result<()> {
        let place = self.data.find_event(event)?;
        self.note(place.file.id, &[place.event.uid, place.file.id], false, Op::Remove { event: place.event.uid });
        Ok(())
    }

    /// Makes these the events of a file, in this order. The answer is their ids.
    pub fn set_events(&mut self, file: u32, events: Vec<EventSource>) -> Result<Vec<u32>> {
        let content = self.data.file(file)?.read()?;
        let mut uids = Vec::with_capacity(events.len());
        let mut touched = Vec::new();
        for event in events {
            uids.push(match event {
                EventSource::Old(event) => event,
                EventSource::New(event) => {
                    let event = self.add(file, event)?;
                    touched.push(event);
                    event
                }
            });
        }
        let mut wanted = HashSet::with_capacity(uids.len());
        let known: HashSet<u32> = content.events().iter().map(|event| event.uid).chain(touched.clone()).collect();
        if !uids.iter().all(|event| known.contains(event) && wanted.insert(*event)) {
            return Err(AppError::not_found("The event isn't in this file"));
        }
        let is_same = content.events().iter().map(|event| event.uid).eq(uids.iter().copied());
        touched.extend(content.events().iter().map(|event| event.uid).filter(|event| !wanted.contains(event)));
        // The file stands for the order. It has one of the project's ids too
        touched.insert(0, file);
        self.note(file, &touched, is_same, Op::Events { file, events: uids.clone() });
        Ok(uids)
    }

    /// What a view selects after the edit and a redo, and after an undo. Without it an undo or redo selects what it changed, and the
    /// edit itself nothing.
    pub fn select(&mut self, after: Vec<u32>, before: Vec<u32>) {
        (self.after, self.before) = (after, before);
    }

    /// `None` when there is nothing to do, so that there is no step to undo. `name` is how the history calls it, such as
    /// `Change Event ID`.
    pub fn finish(self, name: impl Into<String>) -> Option<EditEvents> {
        let docs = self.files.iter().filter_map(|file| self.data.file(*file).ok()?.doc()).collect();
        let of_event = |file: &str, event: &Event| format!("{file} › {}", event.id);
        let new = || {
            let (file, event) = self.new_events.first()?;
            Some(of_event(&self.data.file(*file).ok()?.name, event.event()))
        };
        let old = self.touched.iter().find_map(|id| self.data.find(*id).ok());
        let details = old.map(|place| of_event(&place.file.name, place.event.event())).or_else(new);
        (!self.ops.is_empty()).then(|| EditEvents {
            description: Description { name: name.into(), details },
            docs,
            files: self.files,
            view: None,
            new_events: self.new_events,
            new_lines: self.new_lines,
            forward: self.ops,
            back: Vec::new(),
            touched: self.touched,
            before: self.before,
            after: self.after,
        })
    }
}

fn no_line() -> AppError {
    AppError::not_found("The line isn't in this event any more")
}

pub(super) fn to_u32(count: usize) -> Result<u32> {
    u32::try_from(count).map_err(|error| AppError::internal(error.to_string()))
}

/// Changes event files, in one step. Made by an [`EventEdit`].
pub struct EditEvents {
    description: Description,
    docs: Vec<DocId>,
    files: Vec<u32>,
    /// The view that shows what was changed.
    view: Option<u32>,
    /// With their files, until they are in the project's data.
    new_events: Vec<(u32, EventDoc)>,
    /// The event, and the id of the first line.
    new_lines: Vec<(u32, u32, Vec<Instruction>)>,
    forward: Vec<Op>,
    /// In the order to do them.
    back: Vec<Op>,
    touched: Vec<u32>,
    before: Vec<u32>,
    after: Vec<u32>,
}

impl EditEvents {
    /// How the history calls it.
    #[must_use]
    pub fn described(mut self, description: Description) -> Self {
        self.description = description;
        self
    }

    /// The view that an undo or redo selects something in. Without it nothing is selected.
    #[must_use]
    pub fn shown_in(mut self, view: u32) -> Self {
        self.view = Some(view);
        self
    }

    /// The events and lines that it changes, adds or removes.
    pub fn touched(&self) -> &[u32] {
        &self.touched
    }

    /// Those that a view selects afterwards.
    pub fn selected(&self) -> &[u32] {
        &self.after
    }

    /// Puts what is new where the changes look for it.
    fn bring(&mut self, data: &mut EmevdData) -> Result<()> {
        for (file, event) in std::mem::take(&mut self.new_events) {
            let count = to_u32(event.lines.len())?;
            let content = data.file_mut(file).and_then(|file| file.content.as_mut());
            let content = content.ok_or_else(|| AppError::not_found("The event file isn't open any more"))?;
            let uid = event.uid;
            content.park_event(event);
            data.own(file, uid, uid..uid + 1 + count);
        }
        for (event, first, lines) in std::mem::take(&mut self.new_lines) {
            let count = to_u32(lines.len())?;
            let file = data.find_file(event).ok_or_else(no_line)?;
            let (_, content) = data.owner_mut(event).ok_or_else(no_line)?;
            (first..).zip(lines).for_each(|(line, instruction)| content.park_line(line, instruction));
            data.own(file, event, first..first + count);
        }
        Ok(())
    }

    fn changes(&self, data: &mut EmevdData, selected: &[u32], is_again: bool) -> Changes {
        for file in &self.files {
            if let Some(content) = data.file_mut(*file).and_then(|file| file.content.as_mut()) {
                content.reindex();
            }
        }
        let is_there = |id: &&u32| data.find(**id).is_ok();
        let selected: Vec<u32> = selected.iter().filter(is_there).copied().collect();
        let first = || self.touched.iter().find(is_there).copied().filter(|_| is_again).into_iter().collect();
        let objects: Vec<u32> = if selected.is_empty() { first() } else { selected };
        let reveal = self.view.filter(|_| !objects.is_empty());
        let reveal = reveal.map(|view| Reveal { editor: EDITOR, view, objects });
        Changes { docs: self.docs.clone(), ids: ChangedIds::These(self.touched.clone()), reveal }
    }
}

impl Action for EditEvents {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        if !redo {
            // The edit was made for these files, and they may be closed since
            if let Some(doc) = self.docs.iter().find(|doc| !project.documents().is_open(**doc)) {
                return Err(AppError::not_found(format!("Document {} isn't open any more", doc.0)));
            }
        }
        let data = project.parts.get_mut::<EmevdData>()?;
        if redo {
            // Another view can have changed what this finds, so the way back is another one than the first time
            self.back = self.forward.iter().filter_map(|op| data.run(op)).collect();
            self.back.reverse();
            return Ok(self.changes(data, &self.after, true));
        }
        self.bring(data)?;
        let mut back = Vec::with_capacity(self.forward.len());
        for op in &self.forward {
            match data.run(op) {
                Some(op) => back.push(op),
                None => {
                    for op in back.iter().rev() {
                        data.run(op);
                    }
                    self.changes(data, &[], false);
                    return Err(AppError::not_found("What this edit changes isn't there any more"));
                }
            }
        }
        back.reverse();
        self.back = back;
        Ok(self.changes(data, &self.after, false))
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let data = project.parts.get_mut::<EmevdData>()?;
        for op in &self.back {
            data.run(op);
        }
        Ok(self.changes(data, &self.before, true))
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
