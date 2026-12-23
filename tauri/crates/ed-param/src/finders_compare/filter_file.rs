//! The rules of the Modified Filter and their file, the one of the C# program:
//! `.smithbox/Workflow/Modified Filter/Modified Filter.json`.
//!
//! What only the file knows stays in it: keys of a newer version, of the whole and of each rule. When something in it can't be
//! read, the rest is used, the user is told, and the file is kept as `.bak` before the next change writes it anew. The C# then
//! starts without rules and writes over it.

use sb_contract::{AppError, Result};
use sb_project::vfs::{ProjectFiles, VfsPath, WriteOptions};
use sb_settings::settings::json::{self, Encoder};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};
use ts_rs::TS;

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
}

/// The file as it was last read or written.
#[derive(Debug, Default)]
pub(super) struct File {
    bytes: Option<Vec<u8>>,
    /// It has something that would be lost.
    is_damaged: bool,
}

/// Takes a value out of an object. Notes when it is there and isn't one of its kind.
struct Reader {
    is_damaged: bool,
}

impl Reader {
    fn take<T>(&mut self, from: &mut Map<String, Json>, key: &str, read: impl Fn(&Json) -> Option<T>) -> Option<T> {
        let value = from.shift_remove(key)?;
        let read = read(&value);
        self.is_damaged |= read.is_none();
        read
    }

    fn rule(&mut self, json: Json) -> Option<Rule> {
        let Json::Object(mut rest) = json else {
            self.is_damaged = true;
            return None;
        };
        // C# takes null for an empty one
        let text = |json: &Json| json.as_str().map(str::to_owned).or(json.is_null().then(String::new));
        Some(Rule {
            id: 0,
            enabled: self.take(&mut rest, "Enabled", Json::as_bool).unwrap_or(true),
            params: self.take(&mut rest, "ParamSelector", text).unwrap_or_default(),
            rows: self.take(&mut rest, "RowSelector", text).unwrap_or_default(),
            rest,
        })
    }

    fn rules(&mut self, json: Json) -> Rules {
        let Json::Object(mut rest) = json else {
            self.is_damaged = true;
            return Rules::default();
        };
        let mode = |json: &Json| match json.as_u64()? {
            0 => Some(MatchMode::Any),
            1 => Some(MatchMode::All),
            _ => None,
        };
        let enabled = self.take(&mut rest, "Enabled", Json::as_bool).unwrap_or(true);
        let mode = self.take(&mut rest, "MatchMode", mode).unwrap_or_default();
        let list = |json: &Json| json.as_array().cloned().or(json.is_null().then(Vec::new));
        let rules = self.take(&mut rest, "Rules", list).unwrap_or_default();
        Rules { enabled, mode, rules: rules.into_iter().filter_map(|rule| self.rule(rule)).collect(), rest }
    }
}

impl Rules {
    /// As `JsonSerializer` writes them, with the same bytes.
    fn to_json(&self) -> Result<String> {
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

fn path() -> Result<VfsPath> {
    VfsPath::new(FILE)
}

impl File {
    /// The rules in the file, and why some of it wasn't understood.
    pub fn read(files: &ProjectFiles) -> Result<(Self, Rules, Option<AppError>)> {
        let Some(bytes) = files.project().try_read(&path()?)? else {
            return Ok((Self::default(), Rules::default(), None));
        };
        let mut reader = Reader { is_damaged: false };
        let (rules, problem) = match json::from_str(&json::decode(&bytes)) {
            Ok(json) => (reader.rules(json), None),
            Err(error) => {
                reader.is_damaged = true;
                (Rules::default(), Some(error))
            }
        };
        let problem =
            problem.or(reader.is_damaged.then(|| AppError::invalid("Some of its values are of another kind")));
        Ok((Self { bytes: Some(bytes.to_vec()), is_damaged: reader.is_damaged }, rules, problem))
    }

    /// Whether another program wrote it since.
    pub fn has_changed(&self, files: &ProjectFiles) -> Result<bool> {
        Ok(files.project().try_read(&path()?)?.as_deref() != self.bytes.as_deref())
    }

    pub fn write(&mut self, files: &ProjectFiles, rules: &Rules) -> Result<()> {
        let path = path()?;
        if let Some(old) = self.bytes.as_deref().filter(|_| self.is_damaged) {
            files.write(&path.with_suffix(".bak")?, old, &WriteOptions::NO_COPIES)?;
        }
        let bytes = rules.to_json()?.into_bytes();
        files.write(&path, &bytes, &WriteOptions::NO_COPIES)?;
        *self = Self { bytes: Some(bytes), is_damaged: false };
        Ok(())
    }
}
