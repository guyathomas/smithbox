//! What is written about the functions of the script languages (`ScriptDocs.cs`): what each does, and what its parameters
//! take. It is shown beside what the generated data knows of them, and is in files of its own, so that new data keeps it.
//!
//! | Language | Folder | An entry is found by |
//! |---|---|---|
//! | ESD | `ESD/Docs` | `kind`, and `bank` and `id` of a command or `id` of a function |
//! | HKS | `HAVOK/Script Docs` | `id` of an `Env` or `Act`, `name` of a `Global` |
//! | Lua | `LUA/Docs` | `receiver` and `name` of a method, `name` of a function |

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::ProjectType;
use sb_settings::Assets;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct ScriptDocs {
    pub entries: Vec<ScriptDoc>,
}

/// What is known of one element. Which of the keys it has depends on the language.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct ScriptDoc {
    /// `Command` or `Function` (ESD), `Env`, `Act` or `Global` (HKS), `Method` or `Function` (Lua).
    #[serde(rename = "Type")]
    pub of: Option<String>,
    /// Which scripts of a game have it: `Talk`, `Chr`, `Event` or `AI`.
    pub kind: Option<String>,
    /// What a method is of: `ai` or `goal`.
    pub receiver: Option<String>,
    pub bank: Option<i32>,
    pub id: Option<i32>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub params: Option<Vec<ScriptDocParam>>,
    pub returns: Option<String>,
    /// Not so when it is only the best reading of the scripts.
    pub verified: bool,
}

impl Default for ScriptDoc {
    fn default() -> Self {
        Self {
            of: None,
            kind: None,
            receiver: None,
            bank: None,
            id: None,
            name: None,
            description: None,
            params: None,
            returns: None,
            verified: true,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct ScriptDocParam {
    pub name: Option<String>,
    /// What a value looks like: a type, a range, a unit or an enum.
    pub format: Option<String>,
    pub description: Option<String>,
    pub optional: bool,
}

impl ScriptDocs {
    /// Those of a game from a folder of the assets. Empty when there are none, or the file can't be read. Each file is read once.
    pub fn of(folder: &str, game: ProjectType) -> Arc<Self> {
        static READ: Mutex<Option<HashMap<PathBuf, Arc<ScriptDocs>>>> = Mutex::new(None);
        let path = Assets::path(folder).join(format!("{}.json", game.folder()));
        let mut read = READ.lock();
        let read = read.get_or_insert_default();
        read.entry(path).or_insert_with_key(|path| Arc::new(Self::read(path))).clone()
    }

    fn read(path: &Path) -> Self {
        if !path.exists() {
            return Self::default();
        }
        let docs = std::fs::read(path).map_err(|error| error.to_string());
        let docs = docs.and_then(|data| serde_json::from_slice(&data).map_err(|error| error.to_string()));
        docs.unwrap_or_else(|error| {
            tracing::error!("Failed to read the script descriptions {}: {error}", path.display());
            Self::default()
        })
    }
}

/// What is shown about a word of a script that the mouse rests on. An empty text is one that isn't there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
pub struct ScriptHover {
    pub signature: String,
    /// An empty line starts a paragraph.
    pub description: String,
    pub params: Vec<ScriptHoverParam>,
    pub returns: String,
    pub notes: Vec<String>,
    /// Nobody has confirmed it in the game.
    pub unverified: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
pub struct ScriptHoverParam {
    pub name: String,
    pub format: String,
    pub description: String,
    pub optional: bool,
}

/// The first of two texts that says something.
fn pick<'a>(a: Option<&'a str>, b: &'a str) -> &'a str {
    a.filter(|text| !text.trim().is_empty()).unwrap_or(b)
}

impl ScriptHover {
    /// What the generated data knows, with what is written laid over it. Parameters belong together by their place.
    pub fn with(mut self, doc: Option<&ScriptDoc>) -> Self {
        let written = doc.and_then(|doc| doc.params.as_deref()).unwrap_or_default();
        self.params.resize_with(self.params.len().max(written.len()), ScriptHoverParam::default);
        for (index, param) in self.params.iter_mut().enumerate() {
            if let Some(doc) = written.get(index) {
                param.name = pick(doc.name.as_deref(), &param.name).to_owned();
                param.format = pick(doc.format.as_deref(), &param.format).to_owned();
                param.description = pick(doc.description.as_deref(), &param.description).to_owned();
                param.optional |= doc.optional;
            }
            if param.name.trim().is_empty() {
                param.name = format!("arg{index}");
            }
        }
        if let Some(doc) = doc {
            self.description = pick(doc.description.as_deref(), &self.description).to_owned();
            self.returns = pick(doc.returns.as_deref(), &self.returns).to_owned();
            self.unverified |= !doc.verified;
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_descriptions_can_be_read() {
        for (folder, least) in [("ESD/Docs", 11), ("HAVOK/Script Docs", 1), ("LUA/Docs", 1)] {
            let mut files = 0;
            for file in std::fs::read_dir(Assets::path(folder)).unwrap() {
                let path = file.unwrap().path();
                if path.extension().is_some_and(|extension| extension == "json") {
                    let docs = serde_json::from_slice::<ScriptDocs>(&std::fs::read(&path).unwrap());
                    let docs = docs.unwrap_or_else(|error| panic!("{}: {error}", path.display()));
                    assert!(docs.entries.iter().all(|entry| entry.of.is_some()), "{}", path.display());
                    files += 1;
                }
            }
            assert!(files >= least, "{folder}: {files}");
        }
        assert!(!ScriptDocs::of("ESD/Docs", ProjectType::ER).entries.is_empty());
    }

    #[test]
    fn what_is_written_comes_first() {
        let param =
            |name: &str| ScriptHoverParam { name: name.to_owned(), format: "int".to_owned(), ..Default::default() };
        let known = ScriptHover {
            description: "known".to_owned(),
            returns: "bool".to_owned(),
            params: vec![param("a"), param("")],
            ..ScriptHover::default()
        };
        assert_eq!(known.clone().with(None).params[1].name, "arg1");
        let doc = ScriptDoc {
            description: Some("written".to_owned()),
            returns: Some(" ".to_owned()),
            params: Some(vec![
                ScriptDocParam { name: Some("b".to_owned()), format: Some(String::new()), ..Default::default() },
                ScriptDocParam::default(),
                ScriptDocParam { optional: true, ..Default::default() },
            ]),
            verified: false,
            ..ScriptDoc::default()
        };
        let both = known.with(Some(&doc));
        assert_eq!((both.description.as_str(), both.returns.as_str(), both.unverified), ("written", "bool", true));
        let params: Vec<_> = both.params.iter().map(|of| (of.name.as_str(), of.format.as_str(), of.optional)).collect();
        assert_eq!(params, [("b", "int", false), ("arg1", "int", false), ("arg2", "", true)]);
    }
}
