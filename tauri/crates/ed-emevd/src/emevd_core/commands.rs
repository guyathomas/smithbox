//! What a page or an MCP tool reads and edits. What a view shows and has selected is up to the package `script-emevd-ui`; here every
//! edit names its events and lines.

use sb_contract::{Changes, DocId, HistoryId, Project, Registry, Result, TaskContext, VanillaStatus};
use sb_edit::Edit;
use sb_project::project_model::AliasType;
use sb_scripts::emevd::{ArgDef, ArgRole, DecodedArg, InstrDef, RestBehaviorType};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::actions::EditEvents;
use super::data::{Content, EmevdData, EventDoc, EventFile};
use super::edits::{self, wraps_with, LinePlace, NewValue};
use super::loading::EDITOR;
use super::script::{arg_name, int_of, key_of, BlockKind, Layouts, Line, Slot, Span};
use super::structure::{decompile, rows, Row};
use super::structure_edit::ClipLine;
use super::{check, comments, event_name, file_alias, names, read_files, words, ProblemKind};

pub(super) fn register(r: &mut Registry) {
    r.query("emevd/files", files);
    r.query("emevd/file", file);
    r.query("emevd/event", event);
    r.query("emevd/catalog", catalog);
    r.query("emevd/lines/copy", |project: &Project, args: OfLines| edits::copy_lines(project, &args.lines));
    r.query("emevd/event/suggest-id", suggest_id);
    r.query("emevd/event/check-id", check_id);
    r.query("emevd/event/calls", calls);
    r.edit("emevd/args/set", set_args);
    r.edit("emevd/slot/set", set_slot);
    r.edit("emevd/lines/insert", insert_lines);
    r.edit("emevd/lines/delete", delete_lines);
    r.edit("emevd/lines/duplicate", duplicate_lines);
    r.edit("emevd/lines/step", step_lines);
    r.edit("emevd/lines/move", move_lines);
    r.edit("emevd/lines/wrap", wrap_lines);
    r.edit("emevd/event/add", add_event);
    r.edit("emevd/event/duplicate", duplicate_event);
    r.edit("emevd/event/delete", delete_event);
    r.edit("emevd/event/set-id", set_event_id);
    r.edit("emevd/event/set-rest", set_rest);
    r.task("emevd/read", |cx: TaskContext, args: OfFiles| read_files(&cx, &args.files));
    r.task("emevd/comment/set", |cx: TaskContext, args: SetText| comments::set_comment(&cx, args.item, &args.text));
    r.task("emevd/alias/set", |cx: TaskContext, args: SetText| names::set_alias(&cx, args.item, &args.text));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfEmevdFile")]
pub struct OfFile {
    pub file: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfEmevdFiles")]
pub struct OfFiles {
    pub files: Vec<u32>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfEmevdEvent")]
pub struct OfEvent {
    pub event: u32,
}

/// Lines of one event, in any order.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfEmevdLines")]
pub struct OfLines {
    pub lines: Vec<u32>,
}

/// A comment of an event or line, or an alias of a file or event. An empty text takes it away.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SetEmevdText")]
pub struct SetText {
    pub item: u32,
    pub text: String,
}

/// All event files. There are no `docs`, so that a page asks again after any change: reading a file opens a document that the last
/// answer couldn't name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdFiles")]
pub struct Files {
    pub version: u32,
    /// `common` and `common_func`, then the others by name.
    pub files: Vec<FileInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdFileInfo")]
pub struct FileInfo {
    pub file: u32,
    pub path: String,
    /// `m10_00_00_00`
    pub name: String,
    pub alias: Option<String>,
    /// `common`, `common_func` and their like, whose events other files start.
    pub common: bool,
    pub in_project: bool,
    /// Whether its events are here. If not, `emevd/read` reads them.
    pub read: bool,
    /// Why it couldn't be read.
    pub problem: Option<String>,
    pub event_count: Option<usize>,
    pub unsaved: bool,
    pub vanilla: VanillaStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdFile")]
pub struct FileDetails {
    pub version: u32,
    /// Null as long as it isn't read, when any change can be the one that does it.
    pub docs: Option<Vec<DocId>>,
    pub info: FileInfo,
    /// In the order of the file.
    pub events: Vec<EventInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdEventInfo")]
pub struct EventInfo {
    /// Stays the same whatever happens to the event.
    pub event: u32,
    #[ts(type = "number")]
    pub id: i64,
    /// Its alias, or else the name that the game has for it.
    pub name: Option<String>,
    #[ts(type = "\"Default\" | \"Restart\" | \"End\" | \"Unknown3\"")]
    pub rest: RestBehaviorType,
    pub line_count: usize,
    pub comment: Option<String>,
    pub vanilla: VanillaStatus,
}

/// An event with everything in it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdEvent")]
pub struct EventDetails {
    pub version: u32,
    /// Also those of the files whose events it can start. Null while one of them isn't read, when any change can be the one that does it.
    pub docs: Option<Vec<DocId>>,
    pub file: u32,
    pub info: EventInfo,
    pub lines: Vec<LineInfo>,
    /// The nested view, with nothing collapsed. They name lines by their index.
    pub rows: Vec<Row>,
    /// The brackets of the flat view.
    pub spans: Vec<Span>,
    pub lane_count: usize,
    /// The event's parameters, by their first byte.
    pub slots: Vec<SlotInfo>,
    pub problems: Vec<ProblemInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdLine")]
pub struct LineInfo {
    /// Stays the same when the line is moved.
    pub line: u32,
    pub bank: i32,
    pub id: i32,
    /// `Set Event Flag`, or `2003[66]` when the layouts don't have it.
    pub name: String,
    pub kind: BlockKind,
    /// It ends the event without a condition, so that nothing after it runs.
    pub is_cap: bool,
    pub layer: Option<u32>,
    /// All arguments, as the file has them.
    pub bytes: Vec<u8>,
    /// Null when no layout fits the bytes.
    pub args: Option<Vec<ArgInfo>>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdArg")]
pub struct ArgInfo {
    pub offset: usize,
    pub name: String,
    /// `u8`, `s32`, `f32`
    pub r#type: String,
    /// Null for a decimal that is infinite or no number.
    #[ts(type = "number | null")]
    pub value: f64,
    /// The name of the value, when it is one of a list.
    pub value_name: Option<String>,
    #[ts(type = "\"None\" | \"Entity\" | \"EventFlag\" | \"Param\" | \"Text\" | \"MapId\" | \"MapPart\"")]
    pub role: ArgRole,
    /// The param that it is a row of.
    pub param: Option<String>,
    /// The parameter of the event that is written over the value when the event starts.
    pub slot: Option<SlotInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdSlot")]
pub struct SlotInfo {
    #[ts(type = "number")]
    pub source: i64,
    pub size: i32,
    /// `X0_4`
    pub name: String,
}

impl From<Slot> for SlotInfo {
    fn from(slot: Slot) -> Self {
        Self { source: slot.source, size: slot.size, name: slot.to_string() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdProblem")]
pub struct ProblemInfo {
    pub kind: ProblemKind,
    /// The index of the line. Null for the event itself.
    pub line: Option<usize>,
    /// In the user's language.
    pub text: String,
    /// `label 3`, `4/12`
    pub detail: String,
}

/// The instructions of the game.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(rename = "EmevdCatalog")]
pub struct CatalogInfo {
    pub game: String,
    pub classes: Vec<ClassInfo>,
    pub enums: Vec<EnumInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(rename = "EmevdClass")]
pub struct ClassInfo {
    pub bank: i32,
    pub name: String,
    pub instructions: Vec<InstructionInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdInstruction")]
pub struct InstructionInfo {
    pub id: i32,
    /// `2003[66]`
    pub key: String,
    pub name: String,
    pub args: Vec<ArgDefInfo>,
    /// The last argument can be there any number of times.
    pub repeats: bool,
    /// How many of the game's lines are one.
    pub uses: i32,
    /// `"Certain"` and the like: how well its layout is known.
    pub confidence: Option<String>,
    pub warnings: Option<String>,
    /// Whether it can wrap other lines, with a skip or a goto.
    pub wraps: Option<Wrap>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdWrap")]
pub enum Wrap {
    Skip,
    Goto,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdArgDef")]
pub struct ArgDefInfo {
    pub offset: i32,
    pub name: String,
    pub r#type: String,
    pub default: f64,
    /// The key of the list that its values are from.
    pub r#enum: Option<String>,
    pub optional: bool,
    #[ts(type = "\"None\" | \"Entity\" | \"EventFlag\" | \"Param\" | \"Text\" | \"MapId\" | \"MapPart\"")]
    pub role: ArgRole,
    /// What the role refers to: a param, kinds of entities.
    pub role_type: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdEnum")]
pub struct EnumInfo {
    pub key: String,
    pub name: String,
    pub values: Vec<EnumValueInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdEnumValue")]
pub struct EnumValueInfo {
    #[ts(type = "number")]
    pub value: i64,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SuggestEmevdId")]
pub struct SuggestId {
    pub file: u32,
    /// The event that the new one comes after.
    pub after: Option<u32>,
}

/// An ID that no event of the file has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "SuggestedEmevdId")]
pub struct SuggestedId {
    #[ts(type = "number")]
    pub id: i64,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "CheckEmevdId")]
pub struct CheckId {
    pub file: u32,
    /// The event that is to get the ID. Null for a new one.
    pub event: Option<u32>,
    #[ts(type = "number")]
    pub id: i64,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SetEmevdArgs")]
pub struct SetArgs {
    pub view: u32,
    /// All of them are one step to undo. Those that change nothing are left out.
    pub changes: Vec<ArgChange>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "EmevdArgChange")]
pub struct ArgChange {
    pub line: u32,
    pub offset: usize,
    pub value: NewValue,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SetEmevdSlot")]
pub struct SetSlot {
    pub view: u32,
    pub line: u32,
    /// Of the argument.
    pub offset: usize,
    pub slot: SlotChoice,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "EmevdSlotChoice")]
pub enum SlotChoice {
    /// The value in the file counts.
    None,
    /// The parameter that begins at this byte.
    At(#[ts(type = "number")] i64),
    /// One after all others. Whoever starts the event has to pass a value for it then.
    New,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "InsertEmevdLines")]
pub struct InsertLines {
    pub view: u32,
    pub event: u32,
    pub place: LinePlace,
    pub lines: NewLines,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "NewEmevdLines")]
pub enum NewLines {
    /// Copied ones, with their parameters.
    Copied(Vec<ClipLine>),
    /// An instruction with its default values.
    Instruction { bank: i32, id: i32 },
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "EditEmevdLines")]
pub struct EditLines {
    pub view: u32,
    /// Of one event. The head of a block stands for the whole block.
    pub lines: Vec<u32>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "StepEmevdLines")]
pub struct StepLines {
    pub view: u32,
    pub lines: Vec<u32>,
    pub down: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MoveEmevdLines")]
pub struct MoveLines {
    pub view: u32,
    pub lines: Vec<u32>,
    pub place: LinePlace,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "WrapEmevdLines")]
pub struct WrapLines {
    pub view: u32,
    /// Next to each other in one block.
    pub lines: Vec<u32>,
    pub bank: i32,
    pub id: i32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "AddEmevdEvent")]
pub struct AddEvent {
    pub view: u32,
    pub file: u32,
    /// Null for the end of the file.
    pub after: Option<u32>,
    /// Null for the next one that is free.
    #[ts(type = "number | null")]
    pub id: Option<i64>,
    #[ts(type = "\"Default\" | \"Restart\" | \"End\" | \"Unknown3\"")]
    pub rest: RestBehaviorType,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "EditEmevdEvent")]
pub struct EditEvent {
    pub view: u32,
    pub event: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "SetEmevdEventId")]
pub struct SetEventId {
    pub view: u32,
    pub event: u32,
    #[ts(type = "number")]
    pub id: i64,
    /// Also in the lines of the file that start the event.
    pub update_calls: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SetEmevdRest")]
pub struct SetRest {
    pub view: u32,
    pub events: Vec<u32>,
    #[ts(type = "\"Default\" | \"Restart\" | \"End\" | \"Unknown3\"")]
    pub rest: RestBehaviorType,
}

fn file_info(project: &Project, file: &EventFile) -> Result<FileInfo> {
    let files = project.parts.get::<sb_project::vfs::ProjectFiles>()?;
    Ok(FileInfo {
        file: file.id,
        path: file.path.as_str().to_owned(),
        name: file.name.clone(),
        alias: file_alias(project, file).map(ToOwned::to_owned),
        common: file.is_common(),
        in_project: file.in_project(),
        read: file.content().is_some(),
        problem: file.problem().map(|problem| problem.message.clone()),
        event_count: file.content().map(|content| content.events().len()),
        unsaved: file.doc().is_some_and(|doc| project.documents().is_unsaved(doc)),
        vanilla: file.status(files),
    })
}

fn files(project: &Project, (): ()) -> Result<Files> {
    let files = EmevdData::of(project)?.files().iter().map(|file| file_info(project, file));
    Ok(Files { version: project.version(), files: files.collect::<Result<_>>()? })
}

fn event_info(
    project: &Project,
    file: &EventFile,
    content: &Content,
    doc: &EventDoc,
    vanilla: VanillaStatus,
) -> EventInfo {
    let event = doc.event();
    EventInfo {
        event: doc.uid,
        id: event.id,
        name: event_name(project, file, event).map(ToOwned::to_owned),
        rest: event.rest_behavior,
        line_count: event.instructions.len(),
        comment: content.comment(doc.uid).map(ToOwned::to_owned),
        vanilla,
    }
}

/// With the aliases, whose document changes too.
fn docs(project: &Project, docs: impl IntoIterator<Item = DocId>) -> Vec<DocId> {
    let aliases = [AliasType::Events, AliasType::MapNames];
    let aliases = aliases.into_iter().filter_map(|of| ed_project::metadata_ui::alias_doc(project, of).ok());
    docs.into_iter().chain(aliases).collect()
}

fn file(project: &Project, args: OfFile) -> Result<FileDetails> {
    let file = EmevdData::of(project)?.file(args.file)?;
    let events = file.content().map(|content| {
        let events = content.events().iter().zip(content.statuses());
        events.map(|(event, vanilla)| event_info(project, file, content, event, vanilla)).collect()
    });
    Ok(FileDetails {
        version: project.version(),
        docs: file.doc().map(|doc| docs(project, [doc])),
        info: file_info(project, file)?,
        events: events.unwrap_or_default(),
    })
}

fn arg_info(data: &EmevdData, line: &Line, arg: &DecodedArg) -> ArgInfo {
    let value = arg.value;
    let of_enum = arg.def.enum_key.as_deref().and_then(|key| data.catalog.find_enum(key));
    let value_name = of_enum.and_then(|of| of.value_name(int_of(value)));
    let slot = line.param(arg.offset);
    ArgInfo {
        offset: arg.offset,
        name: arg_name(arg),
        r#type: arg.def.arg_type.name().to_owned(),
        value: match value {
            sb_scripts::emevd::ArgValue::F32(value) => value.into(),
            // At most 32 bits
            value => int_of(value) as f64,
        },
        value_name: value_name.map(ToOwned::to_owned),
        role: arg.def.role,
        param: line.param_name(arg).map(ToOwned::to_owned),
        slot: slot.map(|param| Slot { source: param.source_start_byte, size: param.byte_count }.into()),
    }
}

fn event(project: &Project, args: OfEvent) -> Result<EventDetails> {
    let data = EmevdData::of(project)?;
    let at = data.find_event(args.event)?;
    let (content, doc) = (at.content, at.event);
    let script = data.script(content, doc.event());
    let line = |(line, uid): (&Line, &u32)| LineInfo {
        line: *uid,
        bank: line.instruction.bank,
        id: line.instruction.id,
        name: line.name(),
        kind: line.kind,
        is_cap: line.is_cap,
        layer: line.instruction.layer,
        bytes: line.instruction.arg_data.clone(),
        args: line.args.as_ref().map(|args| args.iter().map(|arg| arg_info(data, line, arg)).collect()),
        comment: content.comment(*uid).map(ToOwned::to_owned),
    };
    let find_event = |id| Some(data.resolve(at.file, id)?.1.event());
    let words = words(project);
    let problems = check(&script, Some(&find_event), None).into_iter().map(|problem| ProblemInfo {
        text: words.get(&problem.kind.key()).to_owned(),
        kind: problem.kind,
        line: problem.line,
        detail: problem.detail,
    });
    let shared = data.files().iter().filter(|file| file.id != at.file.id && data.is_shared(file));
    let shared: Option<Vec<_>> = shared.map(EventFile::doc).collect();
    Ok(EventDetails {
        version: project.version(),
        docs: shared.map(|shared| docs(project, [content.doc].into_iter().chain(shared))),
        file: at.file.id,
        info: event_info(project, at.file, content, doc, content.status(doc)),
        lines: script.lines.iter().zip(doc.lines()).map(line).collect(),
        rows: rows(&decompile(&script), &|_| false).rows,
        spans: script.spans.clone(),
        lane_count: script.lane_count,
        slots: script.slots.iter().copied().map(SlotInfo::from).collect(),
        problems: problems.collect(),
    })
}

fn catalog(project: &Project, (): ()) -> Result<CatalogInfo> {
    let catalog = &EmevdData::of(project)?.catalog;
    let layouts = Layouts::new(catalog, false);
    let arg = |arg: &ArgDef| ArgDefInfo {
        offset: arg.offset,
        name: arg.display_name(),
        r#type: arg.arg_type.name().to_owned(),
        default: arg.default,
        r#enum: arg.enum_key.clone(),
        optional: arg.optional,
        role: arg.role,
        role_type: arg.role_type.clone(),
    };
    let instruction = |def: &InstrDef| InstructionInfo {
        id: def.id,
        key: key_of(def.bank, def.id),
        name: def.display_name().to_owned(),
        args: def.args.iter().map(arg).collect(),
        repeats: def.repeat_last_arg,
        uses: def.uses,
        confidence: def.confidence.clone(),
        warnings: def.warnings.clone(),
        wraps: wraps_with(layouts, def).map(|is_goto| if is_goto { Wrap::Goto } else { Wrap::Skip }),
    };
    let classes = catalog.classes.values().map(|class| ClassInfo {
        bank: class.bank,
        name: class.display_name(),
        instructions: class.instructions.values().map(instruction).collect(),
    });
    let enums = catalog.enums.values().map(|of| EnumInfo {
        key: of.key.clone(),
        name: of.display_name().to_owned(),
        values: of
            .values
            .keys()
            .map(|value| EnumValueInfo { value: *value, name: of.value_name(*value).map(ToOwned::to_owned) })
            .collect(),
    });
    Ok(CatalogInfo {
        game: catalog.game.clone().unwrap_or_default(),
        classes: classes.collect(),
        enums: enums.collect(),
    })
}

fn suggest_id(project: &Project, args: SuggestId) -> Result<SuggestedId> {
    let data = EmevdData::of(project)?;
    let after = args.after.map(|after| data.find_event(after)).transpose()?;
    Ok(SuggestedId { id: edits::suggested_id(data.file(args.file)?.read()?, after.map(|after| after.event.event())) })
}

/// Why the event can't have the ID, or null.
fn check_id(project: &Project, args: CheckId) -> Result<Option<String>> {
    let file = EmevdData::of(project)?.file(args.file)?;
    Ok(edits::check_id(project, file, args.event, args.id).err().map(|error| error.message))
}

/// How many lines of its file start the event by its ID.
fn calls(project: &Project, args: OfEvent) -> Result<usize> {
    let data = EmevdData::of(project)?;
    let at = data.find_event(args.event)?;
    Ok(edits::calls_to(data, at.content, at.event.event().id).len())
}

/// Null when there is nothing to do.
pub(crate) fn run(
    project: &mut Project,
    view: u32,
    edit: impl FnOnce(&Project) -> Result<Option<EditEvents>>,
) -> Result<Option<Changes>> {
    // Before the edit is worked out, or it takes a value that is only shown for the old one
    project.take_back()?;
    let Some(step) = edit(project)? else { return Ok(None) };
    project.execute(HistoryId { editor: EDITOR, view }, Box::new(step.shown_in(view))).map(Some)
}

fn text(project: &Project, key: &str) -> String {
    words(project).get(key).to_owned()
}

fn set_args(project: &mut Project, args: SetArgs) -> Result<Option<Changes>> {
    run(project, args.view, |project| {
        let changes: Vec<_> =
            args.changes.into_iter().map(|change| (change.line, change.offset, change.value)).collect();
        edits::set_args(project, &changes, text(project, "EMEVD_History_Edit_Argument"))
    })
}

fn set_slot(project: &mut Project, args: SetSlot) -> Result<Option<Changes>> {
    run(project, args.view, |project| {
        let source = match args.slot {
            SlotChoice::None => None,
            SlotChoice::At(source) => Some(source),
            SlotChoice::New => Some(edits::new_slot(project, args.line, args.offset)?.source),
        };
        edits::set_slot(project, args.line, args.offset, source, text(project, "EMEVD_History_Change_Parameter"))
    })
}

fn insert_lines(project: &mut Project, args: InsertLines) -> Result<Option<Changes>> {
    run(project, args.view, |project| {
        let (lines, name) = match args.lines {
            NewLines::Copied(lines) => (lines, edits::paste_name(project)),
            NewLines::Instruction { bank, id } => {
                let data = EmevdData::of(project)?;
                let def = edits::find_def(data, bank, id)?;
                let content = data.find_event(args.event)?.content;
                (vec![ClipLine::new(data.layouts(content), def)], edits::insert_name(project, def))
            }
        };
        edits::insert_lines(project, args.event, args.place, lines, name)
    })
}

fn delete_lines(project: &mut Project, args: EditLines) -> Result<Option<Changes>> {
    run(project, args.view, |project| edits::delete_lines(project, &args.lines))
}

fn duplicate_lines(project: &mut Project, args: EditLines) -> Result<Option<Changes>> {
    run(project, args.view, |project| edits::duplicate_lines(project, &args.lines))
}

fn step_lines(project: &mut Project, args: StepLines) -> Result<Option<Changes>> {
    run(project, args.view, |project| edits::step_lines(project, &args.lines, args.down))
}

fn move_lines(project: &mut Project, args: MoveLines) -> Result<Option<Changes>> {
    run(project, args.view, |project| edits::move_lines(project, &args.lines, args.place))
}

fn wrap_lines(project: &mut Project, args: WrapLines) -> Result<Option<Changes>> {
    run(project, args.view, |project| edits::wrap_lines(project, &args.lines, args.bank, args.id))
}

fn add_event(project: &mut Project, args: AddEvent) -> Result<Option<Changes>> {
    run(project, args.view, |project| edits::add_event(project, args.file, args.after, args.id, args.rest))
}

fn duplicate_event(project: &mut Project, args: EditEvent) -> Result<Option<Changes>> {
    let mut ids = None;
    let changes = run(project, args.view, |project| {
        Ok(edits::duplicate_event(project, args.event)?.map(|(step, old, new)| {
            ids = Some((old, new));
            step
        }))
    })?;
    if let Some((old, new)) = ids {
        tracing::info!("{}", words(project).format("EMEVD_Event_Duplicated", &[&old, &new]));
    }
    Ok(changes)
}

/// The log says how many lines still start the event.
fn delete_event(project: &mut Project, args: EditEvent) -> Result<Option<Changes>> {
    let mut found = None;
    let changes = run(project, args.view, |project| {
        let data = EmevdData::of(project)?;
        let at = data.find_event(args.event)?;
        let (id, own) = (at.event.event().id, at.event.lines());
        // Its own go with it. C# counts them too
        let calls = edits::calls_to(data, at.content, id).iter().filter(|(line, _)| !own.contains(line)).count();
        found = Some((id, calls));
        edits::delete_event(project, args.event)
    })?;
    if let Some((id, calls)) = found.filter(|(_, calls)| *calls > 0) {
        tracing::warn!("{}", words(project).format("EMEVD_Event_Deleted_Called", &[&id, &calls]));
    }
    Ok(changes)
}

fn set_event_id(project: &mut Project, args: SetEventId) -> Result<Option<Changes>> {
    run(project, args.view, |project| edits::set_event_id(project, args.event, args.id, args.update_calls))
}

fn set_rest(project: &mut Project, args: SetRest) -> Result<Option<Changes>> {
    run(project, args.view, |project| {
        edits::set_rest_behavior(project, &args.events, args.rest, text(project, "EMEVD_History_Change_Rest"))
    })
}
