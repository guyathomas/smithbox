//! The machine that a view shows, as the blocks that are drawn (`EsdStateView.cs`).

use std::collections::HashSet;

use sb_contract::{Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::chips::{Chip, Chips};
use super::roles::Roles;
use super::views::{EsdViews, Searched, Shown};
use crate::esd_core::checks::{check_machine, Problem, ProblemKind};
use crate::esd_core::expr::ALWAYS;
use crate::esd_core::layout::{machine_label, rows, CommandsOf, Row, RowBlock};
use crate::esd_core::structure::{BranchLook, Code, Flow, Label, StepLook};
use crate::esd_core::{Command, CommandId, CommandKind, CommandList, ConditionId, ObjectId, StateId};

pub(super) fn register(r: &mut Registry) {
    r.query("esd/view/states", states);
}

/// How many problems the tooltip names.
const PROBLEMS_SHOWN: usize = 12;

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "ShowEsdStates")]
pub struct ShowStates {
    pub view: u32,
    /// As nested code, instead of one state after the other.
    pub code: bool,
    /// With the names of what the values stand for.
    pub names: bool,
}

/// There are no `docs`, as names come from many editors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EsdStates")]
pub struct StatesView {
    pub version: u32,
    /// The ID in the game, and `x0 name`.
    pub machine: String,
    pub title: String,
    pub state_count: usize,
    pub called: usize,
    pub unreached: usize,
    /// In the code: how many jumps couldn't be nested.
    pub raw_jumps: usize,
    pub has_catalog: bool,
    pub problem_count: usize,
    /// The first of them.
    pub problems: Vec<String>,
    pub rows: Vec<BlockRow>,
    /// The rows that the search finds. Null without a search.
    pub matches: Option<Vec<usize>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EsdBlockRow")]
pub struct BlockRow {
    pub depth: usize,
    /// The ID of its state in the game.
    pub state: Option<String>,
    /// The id of the state, command or condition. Null for what can't be selected.
    pub block: Option<u32>,
    #[serde(flatten)]
    pub look: BlockLook,
    pub tip: String,
    pub comment: Option<String>,
    pub has_problem: bool,
    /// The search doesn't find it.
    pub dimmed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
#[ts(rename = "EsdBlockLook")]
pub enum BlockLook {
    /// The machine, at the top of the code.
    Function {
        title: String,
        args: usize,
    },
    State {
        name: Option<String>,
        is_start: bool,
        is_unreached: bool,
        /// Only in the code.
        step: Option<StepLook>,
    },
    Section {
        list: CommandList,
    },
    Command {
        name: String,
        style: CommandStyle,
        /// The machine that it runs.
        callee: Option<String>,
        is_missing: bool,
        args: Vec<Chip>,
    },
    Condition {
        /// Null when it is always taken, or its label says it.
        test: Option<Chip>,
        is_always: bool,
        target: Option<String>,
        is_missing: bool,
        has_subconditions: bool,
        /// How many places have it.
        shared: usize,
        end_row: Option<usize>,
        /// What is in it is only shown at another place.
        is_cut: bool,
        /// Only in the code.
        branch: Option<BranchLook>,
    },
    ConditionEnd {
        start_row: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EsdCommandStyle")]
pub enum CommandStyle {
    Known,
    Unknown,
    Call,
    Return,
}

struct Drawing<'a> {
    shown: Shown<'a>,
    chips: Chips<'a>,
    start: Option<i64>,
    unreached: HashSet<i64>,
    problems: HashSet<u32>,
    filter: Filter,
    exact: bool,
}

fn states(project: &Project, args: ShowStates) -> Result<Option<StatesView>> {
    let view = EsdViews::of(project, args.view)?;
    let Some(shown) = view.shown(project)? else { return Ok(None) };
    let Shown { model, machine, states, .. } = shown;
    let roles = Roles::new(project, shown.file)?;
    let catalog = roles.catalog;
    let problems = check_machine(model, machine, catalog);
    let texts = problems.iter().take(PROBLEMS_SHOWN).map(|problem| problem_text(&roles, problem)).collect();
    let (rows, raw_jumps) = match args.code {
        true => {
            let code = Code::new(model, states);
            (code.rows(model, states), code.count(Flow::Goto))
        }
        false => (rows(model, states), 0),
    };
    let title = roles.machine_title(machine);
    let drawing = Drawing {
        shown,
        chips: Chips { roles, with_names: args.names },
        start: states.keys().min().copied(),
        unreached: model.unreached(states),
        problems: problems.iter().map(|problem| problem.block.uid()).collect(),
        filter: view.filter(Searched::States),
        exact: view.search(Searched::States).exact,
    };
    let mut found: Vec<BlockRow> = Vec::with_capacity(rows.len());
    let mut matches = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let mut block = drawing.row(row);
        if !drawing.filter.is_empty() {
            // A foot goes with its head
            block.dimmed = match block.look {
                BlockLook::ConditionEnd { start_row } => found[start_row].dimmed,
                _ => !drawing.is_match(&block),
            };
            if !block.dimmed && !matches!(block.look, BlockLook::ConditionEnd { .. }) {
                matches.push(index);
            }
        }
        found.push(block);
    }
    Ok(Some(StatesView {
        version: project.version(),
        machine: machine.to_string(),
        title,
        state_count: states.len(),
        called: model.call_counts().get(&machine).copied().unwrap_or_default(),
        unreached: drawing.unreached.len(),
        raw_jumps,
        has_catalog: catalog.is_some(),
        problem_count: problems.len(),
        problems: texts,
        rows: found,
        matches: (!drawing.filter.is_empty()).then_some(matches),
    }))
}

fn problem_text(roles: &Roles, problem: &Problem) -> String {
    let (words, state) = (&roles.words, problem.state);
    match &problem.kind {
        ProblemKind::MissingTarget(target) => words.format("ESD_Problem_Missing_Target", &[&state, target]),
        ProblemKind::MissingMachine(machine) => {
            words.format("ESD_Problem_Missing_Machine", &[&state, &machine_label(*machine)])
        }
        ProblemKind::ArgCount { name, count, min, max } => {
            words.format("ESD_Problem_Arg_Count", &[&state, name, count, min, max])
        }
        ProblemKind::Undecoded => words.format("ESD_Problem_Undecoded", &[&state]),
    }
}

impl Drawing<'_> {
    fn row(&self, row: &Row) -> BlockRow {
        let id = row.state_id.unwrap_or_default();
        let (block, look, tip) = match &row.block {
            RowBlock::Function { args } => {
                let (roles, machine) = (&self.chips.roles, self.shown.machine);
                let tip = roles.words.format("ESD_Code_Function_TT", &[&machine_label(machine), args]);
                (None, BlockLook::Function { title: roles.machine_title(machine), args: *args }, tip)
            }
            RowBlock::State { state, look } => {
                (Some(state.uid()), self.state(id, *look), self.state_tip(id, *state, *look))
            }
            RowBlock::Section { list } => (None, BlockLook::Section { list: list_name(*list) }, String::new()),
            RowBlock::Command { command, .. } => {
                let (look, tip) = self.command(*command);
                (Some(command.uid()), look, tip)
            }
            RowBlock::Condition { condition, shared, end_row, is_cut, look, .. } => {
                let look = self.condition(*condition, *shared, *end_row, *is_cut, *look);
                let tip = self.condition_tip(*condition, &look);
                (Some(condition.uid()), look, tip)
            }
            RowBlock::ConditionEnd { start_row } => {
                (None, BlockLook::ConditionEnd { start_row: *start_row }, String::new())
            }
        };
        BlockRow {
            depth: row.depth,
            state: row.state_id.map(|id| id.to_string()),
            block,
            look,
            tip,
            comment: block.and_then(|block| self.shown.file.comment(block)).map(ToOwned::to_owned),
            has_problem: block.is_some_and(|block| self.problems.contains(&block)),
            dimmed: false,
        }
    }

    fn state(&self, id: i64, step: Option<StepLook>) -> BlockLook {
        BlockLook::State {
            name: self.shown.file.state_name(self.shown.machine, id).map(ToOwned::to_owned),
            is_start: self.start == Some(id),
            is_unreached: self.unreached.contains(&id),
            step,
        }
    }

    fn state_tip(&self, id: i64, state: StateId, step: Option<StepLook>) -> String {
        let (words, of) = (&self.chips.roles.words, &self.shown.model[state]);
        let is_start = self.start == Some(id);
        let (entry, during, exit) = (of.entry.len(), of.during.len(), of.exit.len());
        let conditions = of.conditions.len();
        let in_code = match step {
            Some(step) if step.inline => Some("ESD_Code_Inline_TT"),
            Some(_) if !is_start => Some("ESD_Code_Placed_TT"),
            _ => None,
        };
        let first = match in_code {
            Some(key) => words.format(key, &[&id, &entry, &during, &exit, &conditions]),
            None => {
                let key = if is_start { "ESD_States_State_Start_TT" } else { "ESD_States_State_TT" };
                words.format(key, &[&entry, &during, &exit, &conditions])
            }
        };
        let step = step.unwrap_or_default();
        let marks = [
            (step.loop_head, "ESD_Code_Loop_TT"),
            (step.waits, "ESD_Code_Waits_TT"),
            (step.stops, "ESD_Code_Stops_TT"),
        ];
        let marks = marks.iter().filter(|(has, _)| *has).map(|(_, key)| words.get(key).to_owned());
        [first].into_iter().chain(marks).collect::<Vec<_>>().join("\n")
    }

    fn command(&self, id: CommandId) -> (BlockLook, String) {
        let (command, roles) = (&self.shown.model[id], &self.chips.roles);
        let is_known = roles.catalog.is_some_and(|catalog| catalog.def_of(command).is_some());
        let callee = command.callee();
        let args = self.chips.of_args(command);
        let style = match command.kind() {
            CommandKind::CallMachine => CommandStyle::Call,
            CommandKind::Return => CommandStyle::Return,
            CommandKind::Game if is_known => CommandStyle::Known,
            CommandKind::Game | CommandKind::Other => CommandStyle::Unknown,
        };
        let name = roles.command_name(command);
        let tip = self.command_tip(command, &name, &args);
        let is_missing = callee.is_some_and(|callee| self.shown.model.machine(callee).is_none());
        let callee = callee.map(|callee| callee.to_string());
        (BlockLook::Command { name, style, callee, is_missing, args }, tip)
    }

    fn command_tip(&self, command: &Command, name: &str, args: &[Chip]) -> String {
        let (words, catalog) = (&self.chips.roles.words, self.chips.roles.catalog);
        let def = catalog.and_then(|catalog| catalog.def_of(command));
        let mut lines = vec![format!("{}:{}  {name}", command.bank, command.id)];
        let note = match command.kind() {
            CommandKind::CallMachine => Some("ESD_States_Call_TT"),
            CommandKind::Return => Some("ESD_States_Return_TT"),
            CommandKind::Game if def.is_some() => None,
            CommandKind::Game if catalog.is_none() => Some("ESD_States_No_Catalogue_TT"),
            CommandKind::Game => Some("ESD_States_Unknown_Command_TT"),
            CommandKind::Other => Some("ESD_States_Other_Bank_TT"),
        };
        lines.extend(note.map(|key| words.get(key).to_owned()));
        lines.extend(def.and_then(|def| def.comment.clone()).filter(|comment| !comment.is_empty()));
        for (index, arg) in args.iter().enumerate() {
            let name = match def.and_then(|def| def.args.get(index)) {
                Some(def) => format!("{} ({})", def.name.as_deref().unwrap_or("?"), def.value_type),
                None => format!("arg{index}"),
            };
            lines.push(format!("  {name}: {}", arg.line()));
        }
        if let Some(def) = def {
            let (required, most) = (def.required_args(), def.args.len());
            if !(required..=most).contains(&args.len()) {
                lines.push(words.format("ESD_States_Arg_Count_TT", &[&args.len(), &required, &most]));
            }
        }
        lines.join("\n")
    }

    fn condition(
        &self,
        id: ConditionId,
        shared: usize,
        end_row: Option<usize>,
        is_cut: bool,
        branch: Option<BranchLook>,
    ) -> BlockLook {
        let condition = &self.shown.model[id];
        let is_always = condition.evaluator == ALWAYS;
        let is_said = is_always || branch.is_some_and(|branch| branch.label == Label::CallDone);
        BlockLook::Condition {
            test: (!is_said).then(|| self.chips.of_test(&condition.evaluator)),
            is_always,
            target: condition.target.map(|target| target.to_string()),
            is_missing: condition.target.is_some_and(|target| !self.shown.states.contains_key(&target)),
            has_subconditions: !condition.subconditions.is_empty(),
            shared,
            end_row,
            is_cut,
            branch,
        }
    }

    fn condition_tip(&self, id: ConditionId, look: &BlockLook) -> String {
        let BlockLook::Condition { test, shared, branch, is_always, .. } = look else { return String::new() };
        let (words, condition) = (&self.chips.roles.words, &self.shown.model[id]);
        let mut lines = vec![match test {
            Some(test) => test.line(),
            None if *is_always => words.get("ESD_States_Always_TT").to_owned(),
            None => words.get("ESD_Code_Call_Done_TT").to_owned(),
        }];
        match (condition.target, branch) {
            (Some(target), Some(branch)) => {
                let key = match branch.flow {
                    Flow::Inline => "ESD_Code_Inline_Target_TT",
                    Flow::Next => "ESD_Code_Next_TT",
                    Flow::Repeat => "ESD_Code_Repeat_TT",
                    Flow::Goto => "ESD_Code_Goto_TT",
                    Flow::Forward | Flow::Missing | Flow::None => "ESD_Code_Forward_TT",
                };
                lines.push(words.format(key, &[&target]));
            }
            (Some(target), None) => lines.push(words.format("ESD_States_Goes_To_TT", &[&target])),
            (None, _) if !condition.subconditions.is_empty() => {
                lines.push(words.get("ESD_States_Then_TT").to_owned());
            }
            (None, _) => {}
        }
        if *shared > 1 {
            lines.push(words.format("ESD_States_Shared_TT", &[shared]));
        }
        lines.join("\n")
    }

    /// Whether the search finds a block: by one of its texts, or else by all of them together.
    fn is_match(&self, row: &BlockRow) -> bool {
        let words = &self.chips.roles.words;
        let mut texts = Vec::new();
        let state = |id: &str| {
            let name = id.parse().ok().and_then(|id| self.shown.file.state_name(self.shown.machine, id));
            let title = words.format("ESD_States_State_Title", &[&id]);
            [Some(title), Some(id.to_owned()), name.map(ToOwned::to_owned)].into_iter().flatten()
        };
        match &row.look {
            BlockLook::Function { title, .. } => texts.push(title.clone()),
            BlockLook::State { .. } => texts.extend(state(row.state.as_deref().unwrap_or_default())),
            BlockLook::Section { list } => texts.push(words.get(section_key(*list)).to_owned()),
            BlockLook::Command { name, args, .. } => {
                let command = row.block.and_then(|block| self.shown.model.find_command(block));
                if let Some(command) = command.map(|id| &self.shown.model[id]) {
                    texts.extend([format!("{}:{}", command.bank, command.id), command.id.to_string()]);
                }
                texts.push(name.clone());
                texts.extend(args.iter().map(|arg| arg.line().trim_matches(['<', '>']).to_owned()));
            }
            BlockLook::Condition { test, is_always, target, branch, .. } => {
                let label = match branch {
                    Some(branch) => label_key(branch.label),
                    None if *is_always => "ESD_States_Always",
                    None => "ESD_States_If",
                };
                texts.push(words.get(label).to_owned());
                texts.extend(test.as_ref().map(Chip::line));
                texts.extend(target.iter().flat_map(|target| state(target)));
            }
            BlockLook::ConditionEnd { .. } => {}
        }
        texts.retain(|text| !text.is_empty());
        let is_match = |text: &String| self.filter.matches(&Candidate::new(text));
        texts.iter().any(is_match) || !self.exact && !texts.is_empty() && is_match(&texts.join("\n"))
    }
}

pub(super) fn list_name(list: CommandsOf) -> CommandList {
    match list {
        CommandsOf::Entry(_) => CommandList::Entry,
        CommandsOf::During(_) => CommandList::During,
        CommandsOf::Exit(_) => CommandList::Exit,
        CommandsOf::Pass(_) => CommandList::Pass,
    }
}

fn section_key(list: CommandList) -> &'static str {
    match list {
        CommandList::Entry => "ESD_Section_Entry",
        CommandList::During => "ESD_Section_While",
        CommandList::Exit => "ESD_Section_Exit",
        CommandList::Pass => "ESD_Section_Pass",
    }
}

fn label_key(label: Label) -> &'static str {
    match label {
        Label::If => "ESD_Code_If",
        Label::ElseIf => "ESD_Code_Else_If",
        Label::Else => "ESD_Code_Else",
        Label::When => "ESD_Code_When",
        Label::Then => "ESD_Code_Then",
        Label::GoTo => "ESD_Code_Go_To",
        Label::CallDone => "ESD_Code_Call_Done",
    }
}
