//! The rules of the Modified Filter as their file has them, the one of the C# program:
//! `.smithbox/Workflow/Modified Filter/Modified Filter.json`. What only the file knows stays in it, of the whole and of each
//! rule.

use sb_contract::Result;
use sb_settings::settings::json::{self, Encoder};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};
use ts_rs::TS;

use crate::workflow_file::Reader;

pub(super) const FILE: &str = ".smithbox/Workflow/Modified Filter/Modified Filter.json";

/// How the rules work together.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum MatchMode {
    /// A row has to match one of them.
    #[default]
    Any,
    /// It has to match all of them.
    All,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Rules {
    pub enabled: bool,
    pub mode: MatchMode,
    pub rules: Vec<Rule>,
    rest: Map<String, Json>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Rule {
    /// Only for as long as the project is open.
    pub id: u32,
    pub enabled: bool,
    /// Selectors of mass edit. Empty for all.
    pub params: String,
    pub rows: String,
    rest: Map<String, Json>,
}

impl Default for Rules {
    fn default() -> Self {
        Self { enabled: true, mode: MatchMode::Any, rules: Vec::new(), rest: Map::new() }
    }
}

impl Rule {
    pub fn new(id: u32) -> Self {
        Self { id, enabled: true, params: String::new(), rows: String::new(), rest: Map::new() }
    }

    fn read(reader: &mut Reader, mut rest: Map<String, Json>) -> Self {
        Self {
            id: 0,
            enabled: reader.bool(&mut rest, "Enabled").unwrap_or(true),
            params: reader.text(&mut rest, "ParamSelector").unwrap_or_default(),
            rows: reader.text(&mut rest, "RowSelector").unwrap_or_default(),
            rest,
        }
    }
}

impl Rules {
    pub fn read(reader: &mut Reader, mut rest: Map<String, Json>) -> Self {
        let mode = |json: &Json| match json.as_u64()? {
            0 => Some(MatchMode::Any),
            1 => Some(MatchMode::All),
            _ => None,
        };
        let enabled = reader.bool(&mut rest, "Enabled").unwrap_or(true);
        let mode = reader.take(&mut rest, "MatchMode", mode).unwrap_or_default();
        let rules = reader.list(&mut rest, "Rules", Rule::read);
        Self { enabled, mode, rules, rest }
    }

    /// As `JsonSerializer` writes them, with the same bytes.
    pub fn to_json(&self) -> Result<String> {
        let rule = |rule: &Rule| {
            let mut json = Map::new();
            json.insert("Enabled".to_owned(), rule.enabled.into());
            json.insert("ParamSelector".to_owned(), rule.params.clone().into());
            json.insert("RowSelector".to_owned(), rule.rows.clone().into());
            json.extend(rule.rest.clone());
            json
        };
        let mut json = Map::new();
        json.insert("Enabled".to_owned(), self.enabled.into());
        json.insert("MatchMode".to_owned(), (self.mode as u8).into());
        json.insert("Rules".to_owned(), self.rules.iter().map(rule).collect::<Vec<_>>().into());
        json.extend(self.rest.clone());
        json::to_string(&json, Encoder::Default)
    }
}
