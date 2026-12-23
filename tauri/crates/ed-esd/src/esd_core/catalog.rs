//! What the commands and functions of a game are called and take: `Assets/ESD/Catalogues/<game>.json`, made from the
//! scripting documentation of ESDLang.

use std::collections::HashMap;
use std::path::Path;

use indexmap::IndexMap;
use sb_contract::{AppError, InFile, ProjectType, Result};
use serde::Deserialize;

use super::expr_text::is_identifier;
use super::model::{Command, CommandKind, ScriptKind};

/// All of a game.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    pub game: String,
    pub source: String,
    kinds: Vec<KindCatalog>,
}

/// The commands, functions and enums of one kind of script. Each kind has its own IDs.
#[derive(Debug, Clone, Default)]
pub struct KindCatalog {
    /// As [`ScriptKind::name`].
    pub kind: String,
    /// By bank and ID.
    pub commands: IndexMap<(i32, i32), CallDef>,
    pub functions: IndexMap<i32, CallDef>,
    pub enums: IndexMap<String, EnumDef>,
    /// The functions by the names that they can have in the text of an expression, with old names that are still clear.
    /// `None`: several have this name.
    pub function_names: HashMap<String, Option<i32>>,
}

/// A command or function.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct CallDef {
    /// Only of a command.
    pub bank: i32,
    pub id: i32,
    pub name: Option<String>,
    pub old_names: Vec<String>,
    pub args: Vec<ArgDef>,
    pub comment: Option<String>,
    /// A file of the game itself uses it.
    pub seen: bool,
    /// Only of a function.
    pub returns: Option<ReturnDef>,
    pub binary_return: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ReturnDef {
    pub name: Option<String>,
    #[serde(rename = "Type")]
    pub value_type: Option<String>,
    #[serde(rename = "Enum")]
    pub enum_name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ArgDef {
    pub name: Option<String>,
    /// `int`, `bool`, `float`, `string`, `enum`, or `unknown`, which is edited as a whole number.
    #[serde(rename = "Type", default = "unknown", deserialize_with = "arg_type")]
    pub value_type: String,
    /// What the value refers to, in ESDLang's words: `Talk`, `EventFlag`, `Shop`, `Item`, `ItemType`, `Machine`, `Lot`, ...
    pub role: Option<String>,
    #[serde(rename = "Enum")]
    pub enum_name: Option<String>,
    pub optional: bool,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct EnumDef {
    pub name: String,
    pub values: IndexMap<i64, String>,
}

impl CallDef {
    /// How many arguments there must be. The optional ones are at the end.
    pub fn required_args(&self) -> usize {
        self.args.iter().take_while(|arg| !arg.optional).count()
    }
}

impl KindCatalog {
    pub fn command(&self, bank: i32, id: i32) -> Option<&CallDef> {
        self.commands.get(&(bank, id))
    }

    /// `None` for commands of the language too.
    pub fn def_of(&self, command: &Command) -> Option<&CallDef> {
        self.command(command.bank, command.id).filter(|_| command.kind() == CommandKind::Game)
    }

    pub fn function(&self, id: i32) -> Option<&CallDef> {
        self.functions.get(&id)
    }

    pub fn find_enum(&self, name: &str) -> Option<&EnumDef> {
        self.enums.get(name)
    }

    /// The enum that says what the values of an argument mean.
    pub fn enum_of(&self, arg: &ArgDef) -> Option<&EnumDef> {
        self.find_enum(arg.enum_name.as_deref()?)
    }
}

impl Catalog {
    /// The talk scripts of Dark Souls 2 use the commands and functions of its event scripts, so they get theirs.
    pub fn of(&self, kind: ScriptKind) -> Option<&KindCatalog> {
        let find = |kind: ScriptKind| self.kinds.iter().find(|of| of.kind.eq_ignore_ascii_case(kind.name()));
        find(kind).or_else(|| (kind == ScriptKind::Talk).then(|| find(ScriptKind::Event)).flatten())
    }

    /// `assets` is the folder `Assets/ESD`. `None` for a game that has no catalogue.
    pub fn load(game: ProjectType, assets: &Path) -> Result<Option<Self>> {
        use ProjectType::*;
        if !matches!(game, DES | DS1 | DS1R | DS2 | DS2S | BB | DS3 | SDT | ER | NR | AC6) {
            return Ok(None);
        }
        let path = assets.join("Catalogues").join(format!("{}.json", game.folder()));
        let text = std::fs::read_to_string(&path).in_file(&path)?;
        Self::parse(&text).map(Some).in_file(&path)
    }

    pub fn parse(text: &str) -> Result<Self> {
        let file: CatalogFile = serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|error| AppError::invalid(error.to_string()))?;
        let mut kinds: IndexMap<String, KindCatalog> = IndexMap::new();
        for from in file.kinds {
            // Of two with the same name or number the last one counts, except of the values of an enum
            let mut kind = KindCatalog { kind: from.kind, ..KindCatalog::default() };
            kind.commands.extend(from.commands.into_iter().map(|def| ((def.bank, def.id), named(def))));
            kind.functions.extend(from.functions.into_iter().map(|def| (def.id, named(def))));
            for from in from.enums {
                let mut values = IndexMap::new();
                for value in from.values {
                    values.entry(value.value).or_insert(value.name);
                }
                kind.enums.insert(from.name.clone(), EnumDef { name: from.name, values });
            }
            kind.function_names = function_names(&kind.functions);
            kinds.insert(kind.kind.to_ascii_lowercase(), kind);
        }
        Ok(Self { game: file.game, source: file.source, kinds: kinds.into_values().collect() })
    }
}

fn function_names(functions: &IndexMap<i32, CallDef>) -> HashMap<String, Option<i32>> {
    let mut names = HashMap::new();
    for def in functions.values() {
        if let Some(name) = def.name.as_ref().filter(|name| is_identifier(name)) {
            names.entry(name.clone()).and_modify(|id| *id = None).or_insert(Some(def.id));
        }
    }
    let mut old_names = HashMap::new();
    for def in functions.values() {
        for name in def.old_names.iter().filter(|name| is_identifier(name) && !names.contains_key(*name)) {
            let id = old_names.entry(name.clone()).or_insert(Some(def.id));
            *id = id.filter(|id| *id == def.id);
        }
    }
    names.extend(old_names.into_iter().filter(|(_, id)| id.is_some()));
    names
}

/// One without a name goes by its first old one.
fn named(mut def: CallDef) -> CallDef {
    def.name = def.name.or_else(|| def.old_names.first().cloned());
    def
}

fn arg_type<'de, D: serde::Deserializer<'de>>(deserializer: D) -> std::result::Result<String, D::Error> {
    Ok(Option::deserialize(deserializer)?.unwrap_or_else(unknown))
}

fn unknown() -> String {
    "unknown".to_owned()
}

/// The generator of the files leaves out numbers that are 0.
#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct CatalogFile {
    game: String,
    source: String,
    kinds: Vec<KindFile>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct KindFile {
    kind: String,
    commands: Vec<CallDef>,
    functions: Vec<CallDef>,
    enums: Vec<EnumFile>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct EnumFile {
    name: String,
    values: Vec<ValueFile>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct ValueFile {
    value: i64,
    name: String,
}
