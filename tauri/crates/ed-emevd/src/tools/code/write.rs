//! An event file written as a script (`EmevdCode.cs`). The module above says what one looks like.

use std::fmt::Write;

use sb_scripts::emevd::{arg_offsets, pack_args, ArgDef, ArgType, ArgValue, Event, InstrDef, Parameter};
use sb_scripts::tae::ParamValue;

use super::names::CodeNames;
use crate::emevd_core::{decompile, int_of, BlockKind, Layouts, Line, Node, NodeKind, Script, Slot};

const INDENT: &str = "    ";

/// What the words of a file are looked up in.
#[derive(Clone, Copy)]
pub struct Language<'a> {
    pub layouts: Layouts<'a>,
    pub names: &'a CodeNames,
}

/// An event to write, with what the file itself doesn't have.
pub struct Written<'a> {
    pub event: &'a Event,
    /// Shown after its header. Nobody reads it back.
    pub name: Option<&'a str>,
    pub comment: Option<&'a str>,
    /// One for each instruction.
    pub comments: Vec<Option<&'a str>>,
}

/// A script, and where each event and instruction is in it.
#[derive(Debug, Default)]
pub struct Code {
    pub text: String,
    /// In the order of the text.
    pub blocks: Vec<CodeBlock>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodeBlock {
    /// The line of the text.
    pub at: usize,
    pub event: usize,
    /// `None` for the header of the event.
    pub instruction: Option<usize>,
}

/// The arguments of an instruction that is used with this many, as they are decoded. `None` when it can't be.
pub(super) fn form(def: &InstrDef, count: usize) -> Option<Vec<&ArgDef>> {
    let last = def.args.last().filter(|_| def.repeat_last_arg);
    let required = match last {
        Some(_) => def.args.len(),
        None => def.args.iter().take_while(|arg| !arg.optional).count(),
    };
    let all = def.args.iter().chain(std::iter::repeat_n(last, count).flatten());
    let form: Vec<_> = all.take(count).collect();
    (count >= required && form.len() == count).then_some(form)
}

pub(super) fn types_of(form: &[&ArgDef]) -> Vec<ArgType> {
    form.iter().map(|arg| arg.arg_type).collect()
}

/// With a point or an exponent, so that it is seen to be no integer.
fn float_text(value: f32) -> String {
    let text = ParamValue::F32(value).to_string();
    if text.contains(['.', 'E', 'e']) {
        text
    } else {
        text + ".0"
    }
}

pub(super) fn rest_name(event: &Event) -> String {
    format!("{:?}", event.rest_behavior).to_ascii_lowercase()
}

fn slot_of(param: &Parameter) -> Slot {
    Slot { source: param.source_start_byte, size: param.byte_count }
}

pub fn write(language: Language, events: &[Written]) -> Code {
    let mut code = Code::default();
    let mut line = 0;
    for (index, written) in events.iter().enumerate() {
        if index > 0 {
            code.text.push('\n');
            line += 1;
        }
        let script = Script::new(language.layouts, written.event);
        let mut params = vec![Vec::new(); script.lines.len()];
        for param in &written.event.parameters {
            // One that points at no instruction can't be written. That is found when the script is read back
            let at = usize::try_from(param.instruction_index).ok().and_then(|at| params.get_mut(at));
            at.into_iter().for_each(|of| of.push(param));
        }
        let mut writer = Writer { language, written, script: &script, params, index, line, code: &mut code };
        writer.event();
        line = writer.line;
    }
    code
}

/// How the count of a skip, or the label of a goto, is written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FlowArg {
    Shown,
    /// The block says it.
    Omitted,
    /// To the end of this many blocks.
    Break(usize),
}

struct Writer<'w, 'a> {
    language: Language<'a>,
    written: &'w Written<'a>,
    script: &'w Script<'a>,
    /// For each instruction those that write it, in the order of the file.
    params: Vec<Vec<&'a Parameter>>,
    index: usize,
    line: usize,
    code: &'w mut Code,
}

impl Writer<'_, '_> {
    fn add(&mut self, depth: usize, text: &str) {
        self.code.text += &INDENT.repeat(depth);
        self.code.text += text;
        self.code.text.push('\n');
        self.line += 1;
    }

    fn comment(&mut self, depth: usize, comment: Option<&str>) {
        for line in comment.map(|comment| comment.replace('\r', "")).iter().flat_map(|comment| comment.split('\n')) {
            self.add(depth, &if line.is_empty() { "#".to_owned() } else { format!("# {line}") });
        }
    }

    fn mark(&mut self, instruction: Option<usize>) {
        self.code.blocks.push(CodeBlock { at: self.line, event: self.index, instruction });
    }

    fn event(&mut self) {
        let Written { event, name, comment, .. } = self.written;
        self.comment(0, *comment);
        let mut header = format!("event {} {}:", event.id, rest_name(event));
        if let Some(name) = name.filter(|name| !name.trim().is_empty()) {
            header += "  # ";
            header += &name.replace(['\r', '\n'], " ");
        }
        self.mark(None);
        self.add(0, &header);
        self.nodes(&decompile(self.script), 1);
    }

    fn nodes(&mut self, nodes: &[Node], depth: usize) {
        if nodes.is_empty() {
            self.add(depth, "pass");
        }
        nodes.iter().for_each(|node| self.node(node, depth));
    }

    fn node(&mut self, node: &Node, depth: usize) {
        for condition in &node.conditions {
            self.instruction(*condition, depth, FlowArg::Shown, "", "");
        }
        match node.kind {
            NodeKind::Line => {
                let is_skip = self.script.lines[node.line].kind == BlockKind::Skip;
                let exit = node.exit_level.filter(|_| is_skip);
                self.instruction(node.line, depth, exit.map_or(FlowArg::Shown, FlowArg::Break), "", "");
            }
            NodeKind::Skip | NodeKind::Goto => {
                let flow = if node.kind == NodeKind::Skip { FlowArg::Omitted } else { FlowArg::Shown };
                self.instruction(node.line, depth, flow, "", ":");
                self.nodes(&node.body, depth + 1);
                if let Some(line) = node.else_line {
                    self.instruction(line, depth, flow, "else ", ":");
                    self.nodes(&node.else_part, depth + 1);
                }
            }
            NodeKind::Switch => {
                self.add(depth, "switch:");
                self.instruction(node.line, depth + 1, FlowArg::Shown, "", "");
                node.body.iter().for_each(|node| self.node(node, depth + 1));
                if !node.default.is_empty() {
                    self.add(depth, "default:");
                    self.nodes(&node.default, depth + 1);
                }
                for case in &node.cases {
                    self.add(depth, "case:");
                    self.nodes(case, depth + 1);
                }
            }
        }
    }

    fn instruction(&mut self, index: usize, depth: usize, flow: FlowArg, before: &str, after: &str) {
        self.comment(depth, self.written.comments.get(index).copied().flatten());
        self.mark(Some(index));
        let line = &self.script.lines[index];
        let text = self.text(line, &self.params[index], flow);
        // `Skip Unconditionally` over the else part goes without saying
        let is_plain = !before.is_empty()
            && flow == FlowArg::Omitted
            && text == format!("{}()", self.language.names.name(line.instruction.bank, line.instruction.id));
        let text = if is_plain { format!("{}{after}", before.trim_end()) } else { format!("{before}{text}{after}") };
        self.add(depth, &text);
    }

    fn text(&self, line: &Line, params: &[&Parameter], flow: FlowArg) -> String {
        let instruction = line.instruction;
        let mut text = self.named(line, params, flow).unwrap_or_else(|| {
            let bytes: String = instruction.arg_data.iter().map(|byte| format!("{byte:02X}")).collect();
            let mut raw = format!("raw({}, {}, \"{bytes}\"", instruction.bank, instruction.id);
            for param in params {
                let _ = write!(raw, ", {}@{}", slot_of(param), param.target_start_byte);
            }
            raw + ")"
        });
        if let Some(layer) = instruction.layer {
            let _ = write!(text, " layer {layer}");
        }
        text
    }

    /// `None` when that wouldn't give the very bytes and parameters back: without a layout or when they fit no form of it, with a
    /// parameter beside the arguments or two for one, a float that is no number, or something in the bytes between the arguments.
    fn named(&self, line: &Line, params: &[&Parameter], flow: FlowArg) -> Option<String> {
        let (def, args) = (line.def?, line.args.as_ref()?);
        for (index, param) in params.iter().enumerate() {
            let target = param.target_start_byte;
            line.arg_at(target)?;
            if params[..index].iter().any(|other| other.target_start_byte == target) {
                return None;
            }
        }
        form(def, args.len())?;
        let values: Vec<_> = args.iter().map(|arg| arg.value).collect();
        if pack_args(&values, self.language.layouts.big_endian).ok()? != line.instruction.arg_data {
            return None;
        }
        let mut parts = Vec::with_capacity(args.len());
        for arg in args {
            match flow {
                FlowArg::Omitted if line.flow_offset == Some(arg.offset) => continue,
                FlowArg::Break(level) if line.flow_offset == Some(arg.offset) => {
                    parts.push(if level > 0 { format!("break {}", level + 1) } else { "break".to_owned() });
                    continue;
                }
                _ => {}
            }
            let value = match arg.value {
                ArgValue::F32(value) if !value.is_finite() => return None,
                ArgValue::F32(value) => float_text(value),
                value => {
                    let value = int_of(value);
                    let name = self.language.names.value_name(arg.def.enum_key.as_deref(), value);
                    name.map_or_else(|| value.to_string(), str::to_owned)
                }
            };
            let param = params.iter().find(|param| param.target_start_byte == arg.offset as i64);
            parts.push(match param {
                None => value,
                Some(param) if int_of(arg.value) == 0 => slot_of(param).to_string(),
                Some(param) => format!("{}={value}", slot_of(param)),
            });
        }
        Some(format!("{}({})", self.language.names.name(def.bank, def.id), parts.join(", ")))
    }
}

/// The offset of each argument.
pub(super) fn offsets_of(form: &[&ArgDef]) -> Vec<usize> {
    arg_offsets(&types_of(form)).0
}
