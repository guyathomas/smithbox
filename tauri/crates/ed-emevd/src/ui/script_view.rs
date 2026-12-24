//! The event that a view shows, as the blocks that are drawn (`EmevdBlockView.cs`).

use std::collections::HashMap;

use sb_contract::{Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_scripts::emevd::{ArgValue, DecodedArg, Event, Parameter, RestBehaviorType};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::roles::Roles;
use super::views::{EmevdView, EmevdViews, Search, Searched};
use super::OfView;
use crate::emevd_core::{
    arg_name, assign_lanes, decompile, event_name, flat_rows, inline, int_of, rows, structured_lines, At, BlockKind,
    CallArg, EmevdData, EventDoc, EventFile, Line, Node, Row, RowKind, Rows, Script, Slot, Span,
};

pub(super) fn register(r: &mut Registry) {
    r.query("emevd/view", panel);
    r.query("emevd/view/script", script);
    r.edit("emevd/view/follow", |project, args: Follow| follow(project, args));
}

/// What a view shows. There are no `docs`: it changes with the view as well as with the files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdViewPanel")]
pub struct ViewPanel {
    pub version: u32,
    pub file: Option<ShownFile>,
    pub event: Option<u32>,
    /// The selected lines, in the order of the event. None of them: the header of the event is selected.
    pub lines: Vec<u32>,
    /// The line that the properties are of.
    pub active: Option<u32>,
    pub file_search: Search,
    pub event_search: Search,
    pub script_search: Search,
    pub can_go_back: bool,
    /// How many lines were copied.
    pub copied: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "ShownEmevdFile")]
pub struct ShownFile {
    pub file: u32,
    pub name: String,
    /// Whether its events are here. If not, `emevd/view/open-file` reads them.
    pub read: bool,
    /// Why it couldn't be read.
    pub problem: Option<String>,
}

fn panel(project: &Project, args: OfView) -> Result<ViewPanel> {
    let views = project.parts.get::<EmevdViews>()?;
    let view = views.get(args.view)?;
    let event = view.event(project)?.map(|at| at.event);
    let uids = |event: &EventDoc| view.selected(event).into_iter().map(|line| event.lines()[line]).collect();
    Ok(ViewPanel {
        version: project.version(),
        file: view.file(project)?.map(|file| ShownFile {
            file: file.id,
            name: file.name.clone(),
            read: file.content().is_some(),
            problem: file.problem().map(|problem| problem.message.clone()),
        }),
        event: event.map(|event| event.uid),
        lines: event.map(uids).unwrap_or_default(),
        active: event.and_then(|event| Some(event.lines()[view.active(event)?])),
        file_search: view.search(Searched::Files),
        event_search: view.search(Searched::Events),
        script_search: view.search(Searched::Script),
        can_go_back: EmevdViews::can_go_back(project, view),
        copied: views.copied.len(),
    })
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "ShowEmevdScript")]
pub struct ShowScript {
    pub view: u32,
    /// As nested blocks, instead of one line after the other with brackets.
    pub nested: bool,
    /// Calls of the MustSub events of Dark Souls II as what these events do.
    pub inline: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdScriptView")]
pub struct ScriptView {
    pub event: u32,
    #[ts(type = "number")]
    pub id: i64,
    pub name: Option<String>,
    #[ts(type = "\"Default\" | \"Restart\" | \"End\" | \"Unknown3\"")]
    pub rest: RestBehaviorType,
    pub comment: Option<String>,
    /// The parameters of the event: `X0_4`.
    pub slots: Vec<String>,
    pub undecoded_lines: usize,
    pub bad_params: usize,
    /// Jumps past the end of the event, or to a label that isn't there.
    pub broken_jumps: usize,
    pub lines: Vec<ViewLine>,
    pub rows: Vec<ViewRow>,
    /// The jumps that no block shows. They name lines.
    pub brackets: Vec<Span>,
    pub lane_count: usize,
    /// The lines that the search finds, also those in collapsed blocks. Null without a search.
    pub matches: Option<Vec<usize>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdViewRow")]
pub struct ViewRow {
    #[serde(flatten)]
    pub row: Row,
    /// The search doesn't find it.
    pub dimmed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdViewLine")]
pub struct ViewLine {
    pub line: u32,
    /// `2003[66]`
    pub key: String,
    pub name: String,
    /// Whether the layouts have a name for it. If not, `name` is the key.
    pub has_name: bool,
    pub class: Option<String>,
    pub confidence: Option<String>,
    pub kind: BlockKind,
    pub bank: i32,
    pub is_cap: bool,
    pub layer: Option<u32>,
    /// How many blocks it leaves.
    pub exits: Option<usize>,
    /// Null when no layout fits the bytes.
    pub args: Option<Vec<ViewArg>>,
    /// The bytes, when there are no `args`.
    pub raw: String,
    pub starts: Option<StartedEvent>,
    /// Set for a call that is shown as what its event does. The name, kind and arguments are that instruction's then.
    pub call: Option<InlinedCall>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdViewArg")]
pub struct ViewArg {
    /// Of the argument in the line, which is that of the call for one shown as its event. Null for a value that the event fixes.
    pub offset: Option<usize>,
    pub name: String,
    /// The value, or `X0_4`.
    pub text: String,
    /// A parameter of the event sets it.
    pub slot: bool,
    /// What it refers to.
    pub refers: Option<String>,
}

/// The event that a line starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "StartedEmevdEvent")]
pub struct StartedEvent {
    /// Null when there is no such event.
    pub event: Option<u32>,
    /// Its ID and name.
    pub label: String,
    /// When it is in another file.
    pub file: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "InlinedEmevdCall")]
pub struct InlinedCall {
    /// `2000[00]`, of the line itself.
    pub key: String,
    pub name: String,
}

/// The number, or the name that it has in the list of the argument (`EmevdFormat.Value`).
pub fn value_text(data: &EmevdData, arg: &DecodedArg) -> String {
    let value = match arg.value {
        ArgValue::F32(value) => return short_float(value),
        value => int_of(value),
    };
    let of_enum = arg.def.enum_key.as_deref().and_then(|key| data.catalog.find_enum(key));
    let name = of_enum.and_then(|of| of.value_name(value)).filter(|name| !name.is_empty());
    name.map_or_else(|| value.to_string(), ToOwned::to_owned)
}

/// The format `0.###`.
fn short_float(value: f32) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    let text = format!("{value:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// `7600 name`
pub(super) fn event_label(project: &Project, file: &EventFile, event: &Event) -> String {
    match event_name(project, file, event) {
        Some(name) => format!("{} {name}", event.id),
        None => event.id.to_string(),
    }
}

/// `01000000 0A000000`
pub(super) fn hex(bytes: &[u8]) -> String {
    let words = bytes.chunks(4).map(|word| word.iter().map(|byte| format!("{byte:02X}")).collect::<String>());
    words.collect::<Vec<_>>().join(" ")
}

/// The file of the MustSub events.
const MUST_SUB: &str = "SpEffectMustSub";

/// What a call does, as an event of one line. The parameters are the caller's.
pub(super) struct AsEvent {
    pub event: Event,
    pub from: Vec<CallArg>,
}

pub(super) fn as_event(data: &EmevdData, at: &At, line: &Line) -> Option<AsEvent> {
    let (file, target) = data.resolve(at.file, line.starts()?)?;
    if !file.name.eq_ignore_ascii_case(MUST_SUB) {
        return None;
    }
    let inlined = inline(data.layouts(at.content), line, target.event())?;
    let from = inlined.args.iter().map(|arg| arg.from).collect();
    let parameters = inlined.args.iter().filter_map(|arg| {
        let param = arg.param?.clone();
        Some(Parameter { instruction_index: 0, target_start_byte: arg.arg.offset as i64, ..param })
    });
    let event =
        Event { parameters: parameters.collect(), instructions: vec![inlined.instruction], ..target.event().clone() };
    Some(AsEvent { event, from })
}

struct Builder<'a> {
    project: &'a Project,
    data: &'a EmevdData,
    at: At<'a>,
    roles: Roles<'a>,
    inline: bool,
}

impl Builder<'_> {
    fn line(&self, line: &Line, exits: Option<usize>) -> ViewLine {
        let uid = self.at.event.lines()[line.index];
        let starts = line.starts().map(|id| self.started(id));
        let comment = self.at.content.comment(uid).map(ToOwned::to_owned);
        let base = ViewLine { line: uid, exits, starts, comment, ..self.shown(line, None) };
        let Some(call) = self.inline.then(|| as_event(self.data, &self.at, line)).flatten() else { return base };
        let script = self.data.script(self.at.content, &call.event);
        let offsets = call.from.iter().map(|from| match from {
            CallArg::Arg(index) => line.args().get(*index).map(|arg| arg.offset),
            CallArg::Fixed | CallArg::Unaligned => None,
        });
        let shown = self.shown(&script.lines[0], Some(&offsets.collect::<Vec<_>>()));
        let call = Some(InlinedCall { key: base.key, name: base.name });
        ViewLine { line: uid, exits, starts: base.starts, comment: base.comment, layer: base.layer, call, ..shown }
    }

    /// Without what belongs to the line in the event.
    fn shown(&self, line: &Line, offsets: Option<&[Option<usize>]>) -> ViewLine {
        let arg = |(index, arg): (usize, &DecodedArg)| {
            let slot = line.param(arg.offset).map(slot_name);
            ViewArg {
                offset: offsets.map_or(Some(arg.offset), |offsets| offsets.get(index).copied().flatten()),
                name: arg_name(arg),
                slot: slot.is_some(),
                text: slot.unwrap_or_else(|| value_text(self.data, arg)),
                refers: self.roles.describe(line, arg),
            }
        };
        let class = self.data.catalog.classes.get(&line.instruction.bank);
        ViewLine {
            line: 0,
            key: line.key(),
            name: line.name(),
            has_name: line.def.is_some_and(|def| def.name.as_ref().is_some_and(|name| !name.is_empty())),
            class: class.filter(|_| line.def.is_some()).map(|class| class.display_name()),
            confidence: line.def.and_then(|def| def.confidence.clone()),
            kind: line.kind,
            bank: line.instruction.bank,
            is_cap: line.is_cap,
            layer: line.instruction.layer,
            exits: None,
            args: line.args.as_ref().map(|args| args.iter().enumerate().map(arg).collect()),
            raw: if line.fits() { String::new() } else { hex(&line.instruction.arg_data) },
            starts: None,
            call: None,
            comment: None,
        }
    }

    fn started(&self, id: i64) -> StartedEvent {
        let Some((file, event)) = self.data.resolve(self.at.file, id) else {
            return StartedEvent { event: None, label: id.to_string(), file: None };
        };
        StartedEvent {
            event: Some(event.uid),
            label: event_label(self.project, file, event.event()),
            file: (file.id != self.at.file.id).then(|| file.name.clone()),
        }
    }
}

pub(super) fn slot_name(param: &Parameter) -> String {
    Slot { source: param.source_start_byte, size: param.byte_count }.to_string()
}

/// The names and values that a block shows, matched each on its own, and all together unless the search is exact: "a+b" finds
/// them in two arguments of a block.
fn is_found(filter: &Filter, is_exact: bool, line: &ViewLine) -> bool {
    let mut texts: Vec<&str> = vec![&line.name, &line.key];
    texts.extend(line.args.iter().flatten().flat_map(|arg| [&arg.name[..], &arg.text]));
    texts.extend(line.call.iter().flat_map(|call| [&call.key[..], &call.name]));
    if let Some(starts) = line.starts.as_ref().filter(|starts| starts.event.is_some()) {
        texts.push(&starts.label);
        texts.extend(starts.label.split(' ').next());
        texts.extend(starts.file.as_deref());
    }
    texts.retain(|text| !text.is_empty());
    let is_match = |text: &str| filter.matches(&Candidate::new(text));
    texts.iter().any(|text| is_match(text)) || (!is_exact && is_match(&texts.join("\n")))
}

fn exits(nodes: &[Node], levels: &mut HashMap<usize, usize>) {
    for node in nodes {
        levels.extend(node.exit_level.map(|level| (node.line, level + 1)));
        node.parts().for_each(|(_, nodes)| exits(nodes, levels));
    }
}

/// The brackets of the jumps that no block shows, laid out among themselves.
fn brackets(script: &Script, nodes: Option<&[Node]>) -> (Vec<Span>, usize) {
    let shown = nodes.map(structured_lines).unwrap_or_default();
    let mut spans: Vec<_> = script.spans.iter().filter(|span| !shown.contains(&span.from)).cloned().collect();
    let lanes = assign_lanes(&mut spans);
    (spans, lanes)
}

/// Null when the view shows no event.
fn script(project: &Project, args: ShowScript) -> Result<Option<ScriptView>> {
    let (view, data) = (EmevdViews::of(project, args.view)?, EmevdData::of(project)?);
    let Some(at) = view.event(project)? else { return Ok(None) };
    let event = at.event.event();
    let script = data.script(at.content, event);
    let nodes = args.nested.then(|| decompile(&script));
    let mut levels = HashMap::new();
    let laid_out = match &nodes {
        Some(nodes) => {
            exits(nodes, &mut levels);
            rows(nodes, &|head| view.is_collapsed(at.event.lines()[head]))
        }
        None => Rows { rows: flat_rows(&script), hidden: HashMap::new() },
    };
    let roles = Roles::new(project, at.file);
    let builder = Builder { project, data, at, roles, inline: args.inline };
    let lines: Vec<_> = script.lines.iter().map(|line| builder.line(line, levels.get(&line.index).copied())).collect();
    let (brackets, lane_count) = brackets(&script, nodes.as_deref());
    let matches = matches(view, &lines);
    Ok(Some(ScriptView {
        event: at.event.uid,
        id: event.id,
        name: event_name(project, at.file, event).map(ToOwned::to_owned),
        rest: event.rest_behavior,
        comment: at.content.comment(at.event.uid).map(ToOwned::to_owned),
        slots: script.slots.iter().map(ToString::to_string).collect(),
        undecoded_lines: script.undecoded_lines,
        bad_params: script.bad_params,
        broken_jumps: script.spans.iter().filter(|span| span.broken).count(),
        rows: dim(laid_out, matches.as_deref()),
        lines,
        brackets,
        lane_count,
        matches,
    }))
}

fn matches(view: &EmevdView, lines: &[ViewLine]) -> Option<Vec<usize>> {
    // Blanks alone are no search here, as in C#
    if view.search(Searched::Script).text.trim().is_empty() {
        return None;
    }
    let (filter, is_exact) = (view.filter(Searched::Script), view.search(Searched::Script).exact);
    Some((0..lines.len()).filter(|line| is_found(&filter, is_exact, &lines[*line])).collect())
}

/// A row is lit when its line is found, or one that it hides. The foot of a block and the heading of a default part are as the
/// head of their block.
fn dim(laid_out: Rows, matches: Option<&[usize]>) -> Vec<ViewRow> {
    let Rows { rows, hidden } = laid_out;
    let Some(matches) = matches else { return rows.into_iter().map(|row| ViewRow { row, dimmed: false }).collect() };
    let has_line = |row: &Row| matches!(row.kind, RowKind::Line | RowKind::Else | RowKind::Case);
    let mut row_of: HashMap<usize, usize> = hidden;
    row_of.extend(rows.iter().enumerate().filter(|(_, row)| has_line(row)).map(|(index, row)| (row.line, index)));
    let lit: std::collections::HashSet<_> = matches.iter().filter_map(|line| row_of.get(line)).collect();
    let is_lit = |(index, row): (usize, &Row)| match has_line(row) {
        true => lit.contains(&index),
        false => row_of.get(&row.line).is_some_and(|head| lit.contains(head)),
    };
    let dimmed: Vec<_> = rows.iter().enumerate().map(|row| !is_lit(row)).collect();
    rows.into_iter().zip(dimmed).map(|(row, dimmed)| ViewRow { row, dimmed }).collect()
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "FollowEmevdCall")]
pub struct Follow {
    pub view: u32,
    pub line: u32,
}

/// Goes to the event that a line starts. Its file must be read; nothing happens when there is no such event.
fn follow(project: &mut Project, args: Follow) -> Result<()> {
    let data = EmevdData::of(project)?;
    let at = data.find(args.line)?;
    let script = data.script(at.content, at.event.event());
    let id = at.line.and_then(|line| script.lines[line].starts());
    let target = id.and_then(|id| data.resolve(at.file, id)).map(|(_, event)| event.uid);
    target.map_or(Ok(()), |event| EmevdViews::jump_to(project, args.view, event))
}
