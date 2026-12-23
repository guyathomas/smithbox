//! The params (`ParamSearchEngine.cs`).

use sb_contract::{AppError, DocId, Project, Result};

use super::context::SearchContext;
use super::language::{self, Command, Condition, Given, Outcome, Test};
use crate::bank::{Against, Bank, ParamDoc};

pub(super) const COMMANDS: &[Command] = &[
    Command::new("modified", &[], "PARAM_PSE_Modified_TT"),
    Command::new("param", &["PARAM_PSE_Param_Hint_1"], "PARAM_PSE_Param_TT"),
    Command::for_others(
        "auxparam",
        &["PARAM_PSE_AuxParam_Hint_1", "PARAM_PSE_AuxParam_Hint_2"],
        "PARAM_PSE_AuxParam_TT",
    ),
    Command::new("paramtype", &["PARAM_PSE_ParamType_Hint_1"], "PARAM_PSE_ParamType_TT"),
    Command::new("", &["PARAM_PSE_Default_Hint_1"], "PARAM_PSE_Default_TT"),
];

/// `modified && !Npc`
#[derive(Debug, Clone)]
pub struct ParamSearch {
    conditions: Vec<Condition>,
    lenient: bool,
}

struct ParamOf<'a> {
    bank: &'a Bank,
    doc: &'a ParamDoc,
}

impl ParamSearch {
    /// Mistakes in the text come out when it is run.
    pub fn parse(text: &str, lenient: bool) -> Self {
        Self { conditions: language::parse(COMMANDS, text), lenient }
    }

    /// The params that match: those of the project in the order of its files, then those of the other projects it is
    /// compared with. An empty search and one with `!` give the latter too, as in C#. They can't be changed.
    pub fn run(&self, project: &Project, view: u32) -> Result<Vec<DocId>> {
        self.run_in(&SearchContext::new(project, view)?)
    }

    pub fn run_in(&self, cx: &SearchContext) -> Result<Vec<DocId>> {
        let banks = [&cx.banks.primary].into_iter().chain(&cx.banks.others);
        self.run_on(cx, banks.flat_map(|bank| bank.docs().map(move |doc| ParamOf { bank, doc })).collect())
    }

    /// Whether one param matches.
    pub fn matches(&self, cx: &SearchContext, doc: DocId) -> Result<bool> {
        let banks = [&cx.banks.primary].into_iter().chain(&cx.banks.others);
        let found =
            banks.flat_map(|bank| bank.docs().map(move |doc| ParamOf { bank, doc })).find(|of| of.doc.id == doc);
        let found = found.ok_or_else(|| AppError::not_found("The param isn't open any more"))?;
        Ok(!self.run_on(cx, vec![found])?.is_empty())
    }

    fn run_on<'a>(&self, cx: &'a SearchContext<'a>, params: Vec<ParamOf<'a>>) -> Result<Vec<DocId>> {
        let found = language::prepare(cx, &self.conditions, self.lenient, filter)?.run(params)?;
        Ok(found.into_iter().map(|of| of.doc.id).collect())
    }
}

fn filter<'a>(given: Given<'a>) -> Outcome<Test<'a, ParamOf<'a>>> {
    let cx = given.cx;
    let primary = &cx.banks.primary;
    let is_in = |of: &ParamOf, bank: &Bank| std::ptr::eq(of.bank, bank);
    Ok(match given.name {
        "modified" => {
            Box::new(move |of| Ok(is_in(of, primary) && !cx.banks.changed_rows(of.doc.id, Against::Vanilla).is_empty()))
        }
        "auxparam" => {
            let bank = cx.banks.others.iter().find(|bank| bank.name() == given.args[0]);
            let bank = bank.ok_or_else(|| cx.invalid("PARAM_RSE_AuxProp_Error_Missing_AuxBank", &[&given.args[0]]))?;
            let pattern = given.pattern(1)?;
            Box::new(move |of| Ok(is_in(of, bank) && cx.is_match(&pattern, &of.doc.name)?))
        }
        "paramtype" => {
            let pattern = given.pattern(0)?;
            Box::new(move |of| {
                let param_type = of.doc.param().param_type.as_deref().unwrap_or_default();
                Ok(is_in(of, primary) && cx.is_match(&pattern, param_type)?)
            })
        }
        _ => {
            let pattern = given.pattern(0)?;
            Box::new(move |of| Ok(is_in(of, primary) && cx.is_match(&pattern, &of.doc.name)?))
        }
    })
}
