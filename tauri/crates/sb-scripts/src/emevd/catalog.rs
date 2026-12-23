//! Smithbox's instruction layouts for one game: Assets/EMEVD/Layouts/<GAME>.json. They name every instruction and its
//! arguments, as the games' own common.emedf files do.

use super::args::ArgType;
use indexmap::IndexMap;
use sb_io::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EmevdCatalog {
    pub game: Option<String>,
    /// By bank.
    pub classes: IndexMap<i32, ClassDef>,
    /// By key.
    pub enums: IndexMap<String, EnumDef>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ClassDef {
    pub bank: i32,
    pub name: Option<String>,
    pub japanese_name: Option<String>,
    /// By ID.
    pub instructions: IndexMap<i32, InstrDef>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct InstrDef {
    pub bank: i32,
    pub id: i32,
    pub key: Option<String>,
    pub name: Option<String>,
    pub japanese_name: Option<String>,
    /// Where the layout comes from: Own, Shared, Borrowed, Exe or Inferred.
    pub confidence: Option<String>,
    pub source: Option<String>,
    pub exe: Option<String>,
    pub name_source: Option<String>,
    pub warnings: Option<String>,
    /// How often the game's own files use it.
    pub uses: i32,
    pub lengths: Vec<i32>,
    /// The last argument repeats to fill the instruction (Initialize Event's args).
    pub repeat_last_arg: bool,
    pub args: Vec<ArgDef>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArgDef {
    pub offset: i32,
    pub arg_type: ArgType,
    pub name: Option<String>,
    pub japanese_name: Option<String>,
    pub enum_key: Option<String>,
    pub default: f64,
    pub format: Option<String>,
    /// Some vanilla uses stop before this argument.
    pub optional: bool,
    /// Not in a shipped definition: inferred from the data.
    pub inferred: bool,
    pub role: ArgRole,
    /// Entity kinds (comma list), the param or FMG name, the map part (Area/Block/Region/Index), or for a param picked
    /// by another argument, value:param pairs ("0:EquipParamWeapon,1:EquipParamProtector").
    pub role_type: Option<String>,
    /// The offset of the argument whose value picks the param (Item Type for Item ID).
    pub role_selector: Option<i32>,
    /// Reference (DarkScript3 meta types) or Shipped (the game's Japanese argument name).
    pub role_source: Option<String>,
}

/// What an argument's value refers to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArgRole {
    #[default]
    None,
    Entity,
    EventFlag,
    Param,
    Text,
    /// A whole map ID (AABBCCDD).
    MapId,
    /// One part of a map ID split over several arguments.
    MapPart,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EnumDef {
    pub key: String,
    pub name: Option<String>,
    pub values: IndexMap<i64, EnumValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EnumValue {
    pub name: Option<String>,
    pub japanese_name: Option<String>,
}

impl EmevdCatalog {
    pub fn from_json(json: &str) -> Result<Self> {
        let json = json.trim_start_matches('\u{FEFF}');
        let root: Value =
            serde_json::from_str(json).map_err(|e| Error::invalid_data(format!("Invalid EMEVD layout: {e}")))?;

        let mut catalog = Self { game: text(&root, "Game"), ..Self::default() };
        for c in array(&root, "Classes")? {
            let class = ClassDef::from_json(c)?;
            catalog.classes.insert(class.bank, class);
        }
        if root.get("Enums").is_some() {
            for e in array(&root, "Enums")? {
                let def = EnumDef::from_json(e)?;
                catalog.enums.insert(def.key.clone(), def);
            }
        }
        Ok(catalog)
    }

    pub fn find(&self, bank: i32, id: i32) -> Option<&InstrDef> {
        self.classes.get(&bank)?.instructions.get(&id)
    }

    pub fn find_enum(&self, key: &str) -> Option<&EnumDef> {
        self.enums.get(key)
    }
}

impl ClassDef {
    pub fn display_name(&self) -> String {
        filled(&self.name).map_or_else(|| format!("Bank {}", self.bank), str::to_owned)
    }

    fn from_json(c: &Value) -> Result<Self> {
        let bank = int(c, "Bank")?;
        let mut instructions = IndexMap::new();
        for i in array(c, "Instructions")? {
            let instruction = InstrDef::from_json(i, bank)?;
            instructions.insert(instruction.id, instruction);
        }
        Ok(Self { bank, name: text(c, "Name"), japanese_name: text(c, "JapaneseName"), instructions })
    }
}

impl InstrDef {
    /// The English name, or the key for a layout without one.
    pub fn display_name(&self) -> &str {
        filled(&self.name).or(self.key.as_deref()).unwrap_or_default()
    }

    fn from_json(i: &Value, bank: i32) -> Result<Self> {
        let mut lengths = Vec::new();
        if i.get("Lengths").is_some() {
            for length in array(i, "Lengths")? {
                lengths.push(as_int(length, "Lengths")?);
            }
        }
        Ok(Self {
            bank,
            id: int(i, "ID")?,
            key: text(i, "Key"),
            name: text(i, "Name"),
            japanese_name: text(i, "JapaneseName"),
            confidence: text(i, "Confidence"),
            source: text(i, "Source"),
            exe: text(i, "Exe"),
            name_source: text(i, "NameSource"),
            warnings: text(i, "Warnings"),
            uses: if i.get("Uses").is_some() { int(i, "Uses")? } else { 0 },
            lengths,
            repeat_last_arg: flag(i, "RepeatLastArg"),
            args: array(i, "Args")?.iter().map(ArgDef::from_json).collect::<Result<_>>()?,
        })
    }
}

impl ArgDef {
    /// The English name, else the shipped name, else the offset.
    pub fn display_name(&self) -> String {
        filled(&self.name)
            .or(filled(&self.japanese_name))
            .map_or_else(|| format!("+{:02X}", self.offset), str::to_owned)
    }

    /// The param this argument is a row of, given the value of the selector argument when there is one.
    pub fn param_for(&self, selector_value: i64) -> Option<&str> {
        let role_type = self.role_type.as_deref().filter(|_| self.role == ArgRole::Param)?;
        if self.role_selector.is_none() {
            return Some(role_type);
        }
        role_type.split(',').find_map(|pair| {
            let (value, param) = pair.split_once(':')?;
            (value.trim().parse() == Ok(selector_value) && !param.contains(':')).then_some(param)
        })
    }

    fn from_json(a: &Value) -> Result<Self> {
        let type_name = text(a, "Type").unwrap_or_default();
        let role = match text(a, "Role").as_deref() {
            Some("Entity") => ArgRole::Entity,
            Some("EventFlag") => ArgRole::EventFlag,
            Some("Param") => ArgRole::Param,
            Some("Text") => ArgRole::Text,
            Some("MapId") => ArgRole::MapId,
            Some("MapPart") => ArgRole::MapPart,
            _ => ArgRole::None,
        };
        Ok(Self {
            offset: int(a, "Offset")?,
            arg_type: ArgType::from_name(&type_name)
                .ok_or_else(|| Error::invalid_data(format!("Unknown EMEVD arg type '{type_name}'")))?,
            name: text(a, "Name"),
            japanese_name: text(a, "JapaneseName"),
            enum_key: text(a, "Enum"),
            default: a.get("Default").and_then(Value::as_f64).unwrap_or(0.0),
            format: text(a, "Format"),
            optional: flag(a, "Optional"),
            inferred: flag(a, "Inferred"),
            role,
            role_type: text(a, "RoleType"),
            // -1 stands for none
            role_selector: match a.get("RoleSelector").filter(|v| v.is_number()) {
                Some(selector) => Some(as_int(selector, "RoleSelector")?).filter(|&s| s >= 0),
                None => None,
            },
            role_source: text(a, "RoleSource"),
        })
    }
}

impl EnumDef {
    pub fn display_name(&self) -> &str {
        filled(&self.name).unwrap_or(&self.key)
    }

    /// The English name of a value, else the shipped one.
    pub fn value_name(&self, value: i64) -> Option<&str> {
        let value = self.values.get(&value)?;
        filled(&value.name).or(value.japanese_name.as_deref())
    }

    fn from_json(e: &Value) -> Result<Self> {
        let mut values = IndexMap::new();
        for v in array(e, "Values")? {
            let value = v.get("Value").and_then(Value::as_i64).ok_or_else(|| wrong("Value"))?;
            values.insert(value, EnumValue { name: text(v, "Name"), japanese_name: text(v, "JapaneseName") });
        }
        Ok(Self { key: text(e, "Key").ok_or_else(|| wrong("Key"))?, name: text(e, "Name"), values })
    }
}

fn filled(text: &Option<String>) -> Option<&str> {
    text.as_deref().filter(|t| !t.is_empty())
}

fn wrong(name: &str) -> Error {
    Error::invalid_data(format!("Missing or wrong '{name}' in the EMEVD layout"))
}

fn text(value: &Value, name: &str) -> Option<String> {
    value.get(name)?.as_str().map(str::to_owned)
}

fn flag(value: &Value, name: &str) -> bool {
    value.get(name) == Some(&Value::Bool(true))
}

fn as_int(value: &Value, name: &str) -> Result<i32> {
    value.as_i64().and_then(|v| v.try_into().ok()).ok_or_else(|| wrong(name))
}

fn int(value: &Value, name: &str) -> Result<i32> {
    as_int(value.get(name).ok_or_else(|| wrong(name))?, name)
}

fn array<'a>(value: &'a Value, name: &str) -> Result<&'a Vec<Value>> {
    value.get(name).and_then(Value::as_array).ok_or_else(|| wrong(name))
}
