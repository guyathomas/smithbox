//! Rows that the user chose before: `selection` and `clipboard`, with a row search behind `&&`
//! (`ParamAndRowSearchEngine.cs`, `MultiStageSearchEngine.cs`).

use sb_contract::{Project, Result};

use super::context::{RowRef, SearchContext};
use super::language::{self, handles, Command, Condition, Given, Outcome, Test};
use super::rows::RowSearch;
use crate::bank::{ParamBanks, ParamDoc};
use crate::edit_core::{Clipboard, ParamViews};

pub(super) const COMMANDS: &[Command] = &[
    Command::new("selection", &[], "PARAM_PARSE_Selection_TT"),
    Command::new("clipboard", &[], "PARAM_PARSE_Clipboard_TT"),
];

/// `selection && name Sword.*`
#[derive(Debug, Clone)]
pub struct GivenRowSearch {
    source: Vec<Condition>,
    rows: RowSearch,
    lenient: bool,
}

/// Rows of one param, selected or copied.
#[derive(Debug, Clone)]
pub struct GivenRows<'a> {
    /// The param of the project that they are in or were copied from.
    pub doc: &'a ParamDoc,
    pub rows: Vec<RowRef<'a>>,
}

impl<'a> GivenRows<'a> {
    /// The selection of a view.
    pub fn selected(project: &'a Project, view: u32) -> Result<Option<Self>> {
        let view = project.parts.get::<ParamViews>()?.get(view)?;
        let doc = view.param().and_then(|param| project.parts.get::<ParamBanks>().ok()?.doc(param));
        Ok(doc.map(|doc| {
            let rows = view.rows().iter().filter_map(|row| RowRef::new(doc, doc.index(*row)?)).collect();
            Self { doc, rows }
        }))
    }

    /// What was copied last.
    pub fn copied(project: &'a Project) -> Option<Self> {
        let clipboard = project.parts.get::<Clipboard>().ok()?;
        let doc = project.parts.get::<ParamBanks>().ok()?.doc(clipboard.param?)?;
        Some(Self { doc, rows: clipboard.rows.iter().map(|row| RowRef::copied(doc, row)).collect() })
    }
}

impl GivenRowSearch {
    /// Whether the first stage of a mass edit command is one of these.
    pub fn handles(text: &str) -> bool {
        handles(COMMANDS, text)
    }

    /// Mistakes in the text come out when it is run.
    pub fn parse(text: &str, lenient: bool) -> Self {
        let (source, rows) = text.split_once("&&").unwrap_or((text, ""));
        Self { source: language::parse(COMMANDS, source), rows: RowSearch::parse(rows, lenient), lenient }
    }

    /// Either can be `None`, for nothing selected or copied. Of both only what the search is for comes back: `!selection` is the
    /// clipboard. C# can mix them up when a search is for both; here the rows are searched in the param they are of.
    pub fn run<'a>(
        &self,
        cx: &'a SearchContext<'a>,
        selection: Option<GivenRows<'a>>,
        clipboard: Option<GivenRows<'a>>,
    ) -> Result<Vec<GivenRows<'a>>> {
        let sources = selection.map(|rows| ("selection", rows)).into_iter();
        let sources = sources.chain(clipboard.map(|rows| ("clipboard", rows))).collect();
        let sources = language::prepare(cx, &self.source, self.lenient, filter)?.run(sources)?;
        let in_param = |(_, given): (_, GivenRows<'a>)| {
            let rows = self.rows.run_on(cx, given.doc, given.rows)?;
            Ok(GivenRows { doc: given.doc, rows })
        };
        sources.into_iter().map(in_param).collect()
    }
}

fn filter<'a>(given: Given<'a>) -> Outcome<Test<'a, (&'static str, GivenRows<'a>)>> {
    Ok(Box::new(move |(source, _)| Ok(*source == given.name)))
}
