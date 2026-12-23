use sb_contract::{Project, Registry, Result};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::help::{help, OperationKind};
use super::{apply, preview};
use crate::bank::ParamBanks;
use crate::edit_core::Clipboard;
use crate::search_engine::{self, SearchKind, Variables};

pub fn register(r: &mut Registry) {
    r.edit("param/mass-edit/apply", |project, args: MassEditScript| apply(project, args.view, &args.script));
    r.edit("param/mass-edit/preview", |project, args: MassEditScript| preview(project, args.view, &args.script));
    r.query("param/mass-edit/help", |project, (): ()| mass_edit_help(project));
}

/// `selection` and `selected` are those of the view.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct MassEditScript {
    pub view: u32,
    pub script: String,
}

/// What a script can be made of. The texts are in the user's language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MassEditHelp {
    pub operations: Vec<MassEditOperation>,
    pub filters: Vec<MassEditFilter>,
    /// The names of the other projects whose params are loaded. Without one, what is `forOthers` is of no use.
    pub others: Vec<String>,
    /// Whether there are rows for `clipboard`.
    pub has_copies: bool,
    /// In the order they were made.
    pub variables: Vec<MassEditVariable>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MassEditOperation {
    pub kind: OperationKind,
    pub name: &'static str,
    /// What each argument is.
    pub args: Vec<String>,
    pub text: String,
    pub for_others: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MassEditFilter {
    pub kind: FilterKind,
    /// Empty for the filter that is used when the text starts with no other name.
    pub name: &'static str,
    /// What each argument is. The last one takes the rest of the text.
    pub args: Vec<String>,
    pub text: String,
    pub for_others: bool,
}

/// What a filter is for, in the order of the parts of a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MassEditFilterKind")]
pub enum FilterKind {
    /// `selection` and `clipboard`
    GivenRows,
    Vars,
    Params,
    Rows,
    Fields,
}

impl From<SearchKind> for FilterKind {
    fn from(kind: SearchKind) -> Self {
        match kind {
            SearchKind::GivenRows => Self::GivenRows,
            SearchKind::Vars => Self::Vars,
            SearchKind::Params => Self::Params,
            SearchKind::Rows => Self::Rows,
            SearchKind::Fields => Self::Fields,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct MassEditVariable {
    pub name: String,
    pub value: String,
}

fn mass_edit_help(project: &Project) -> Result<MassEditHelp> {
    let words = project.shared.get::<Localization>();
    let text = |key: &str| words.get(key).to_owned();
    let texts = |keys: &[&str]| keys.iter().map(|key| text(key)).collect();
    let operations = help().into_iter().map(|help| MassEditOperation {
        kind: help.kind,
        name: help.name,
        args: texts(help.args),
        text: text(help.text),
        for_others: help.for_others,
    });
    let filters = search_engine::help().into_iter().map(|help| MassEditFilter {
        kind: help.kind.into(),
        name: help.name,
        args: texts(help.args),
        text: text(help.text),
        for_others: help.for_others,
    });
    let variables = project.parts.get::<Variables>().map(|variables| &variables.0).into_iter().flatten();
    Ok(MassEditHelp {
        operations: operations.collect(),
        filters: filters.collect(),
        others: project.parts.get::<ParamBanks>()?.others.iter().map(|bank| bank.name().to_owned()).collect(),
        has_copies: project.parts.get::<Clipboard>().is_ok_and(|clipboard| !clipboard.rows.is_empty()),
        variables: variables
            .map(|(name, value)| MassEditVariable { name: name.clone(), value: value.to_string() })
            .collect(),
    })
}
