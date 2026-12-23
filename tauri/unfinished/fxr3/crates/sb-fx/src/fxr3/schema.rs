use super::FxrAction;
use regex::{Captures, Regex};
use sb_io::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

/// The games the schema has layouts for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FxrGame {
    #[serde(rename = "DS3")]
    Ds3,
    #[serde(rename = "SDT")]
    Sdt,
    #[serde(rename = "ER")]
    Er,
    #[serde(rename = "AC6")]
    Ac6,
    #[serde(rename = "NR")]
    Nr,
}

impl FxrGame {
    pub const ALL: [Self; 5] = [Self::Ds3, Self::Sdt, Self::Er, Self::Ac6, Self::Nr];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Ds3 => "DS3",
            Self::Sdt => "SDT",
            Self::Er => "ER",
            Self::Ac6 => "AC6",
            Self::Nr => "NR",
        }
    }

    /// Whether the game's files store `FxrProperty::pack_type_enum_b`. Otherwise it is 0 in new files.
    pub(super) const fn packs_type(self) -> bool {
        matches!(self, Self::Ds3 | Self::Sdt | Self::Er)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FxrFieldType {
    Bool,
    Int,
    Float,
    Vec2,
    Vec3,
    Vec4,
}

impl FxrFieldType {
    pub const fn words(self) -> usize {
        match self {
            Self::Bool | Self::Int | Self::Float => 1,
            Self::Vec2 => 2,
            Self::Vec3 => 3,
            Self::Vec4 => 4,
        }
    }
}

/// The names and types of the values of every action in each game: `fxr_schema.json`, which is made from fxr-main.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FxrSchema {
    /// The version of fxr-main.
    pub source: Option<String>,
    /// In the order of the file.
    pub actions: Vec<FxrActionDef>,
    pub enums: Vec<FxrEnumDef>,
    /// The action slots of a type of config in the order of the file, with the types of action that can be in each.
    /// Configs that aren't listed have no fixed slots.
    pub config_slots: BTreeMap<i32, Vec<Vec<i32>>>,
    /// The action slots by name, such as Emitter.
    pub slots: BTreeMap<String, FxrSlotDef>,
    #[serde(skip)]
    actions_by_type: HashMap<i32, usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FxrSlotDef {
    /// Whether it can be left empty.
    pub nullable: bool,
    /// The name of its default action.
    pub default: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FxrEnumDef {
    pub name: String,
    pub description: Option<String>,
    pub members: Vec<FxrEnumMember>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FxrEnumMember {
    pub name: String,
    pub value: i32,
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FxrActionDef {
    pub r#type: i32,
    pub name: String,
    pub slot: Option<String>,
    pub is_appearance: bool,
    pub is_particle: bool,
    pub description: Option<String>,
    pub props: Vec<FxrPropDef>,
    pub layouts: Vec<FxrActionLayout>,
}

/// A value of an action: a field, a property or a section 10 list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FxrPropDef {
    pub name: String,
    /// The type in fxr-main, such as `Vector4Value` or `BlendMode | ScalarProperty`.
    pub type_script_type: Option<String>,
    pub r#enum: Option<String>,
    /// texture, model, anibnd or sound if the value is the ID of one.
    pub resource: Option<String>,
    pub texture_type: Option<String>,
    /// What a property's curve goes along, such as `ParticleAge`.
    pub argument: Option<String>,
    pub scale: Option<String>,
    pub time: Option<String>,
    pub color: Option<String>,
    pub components: i32,
    pub is_section10: bool,
    pub description: Option<String>,
    /// A number, bool, list or the name of an enum's member with the enum's.
    pub default: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FxrFieldSlot {
    pub name: String,
    pub r#type: FxrFieldType,
    /// Where it starts in its list, in words.
    pub word: usize,
}

/// What an action's lists hold in one game.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FxrActionLayout {
    pub game: FxrGame,
    /// The game doesn't have the action, for which fxr-main writes another.
    pub fallback: bool,
    pub fields1: Vec<FxrFieldSlot>,
    pub fields2: Vec<FxrFieldSlot>,
    pub properties1: Vec<String>,
    pub properties2: Vec<String>,
    pub section10s: Vec<String>,
}

impl FxrSchema {
    pub fn parse(json: &str) -> Result<Self> {
        let root: Value = serde_json::from_str(json).map_err(|e| Error::invalid_data(format!("FXR schema: {e}")))?;
        let root = object(&root)?;

        let mut enums = Vec::new();
        for (name, value) in object(get(root, "enums")?)? {
            let value = object(value)?;
            let mut members = Vec::new();
            for (name, member) in object(get(value, "members")?)? {
                let member = object(member)?;
                members.push(FxrEnumMember {
                    name: name.clone(),
                    value: int(get(member, "value")?)?,
                    description: description(member),
                });
            }
            enums.push(FxrEnumDef { name: name.clone(), description: description(value), members });
        }

        let mut actions: Vec<FxrActionDef> = Vec::new();
        let mut actions_by_type = HashMap::new();
        for value in list(get(root, "actions")?)? {
            let action = parse_action(object(value)?)?;
            let index = *actions_by_type.entry(action.r#type).or_insert(actions.len());
            if index == actions.len() {
                actions.push(action);
            } else {
                actions[index] = action;
            }
        }

        let mut slots = BTreeMap::new();
        for (name, slot) in root.get("slots").map(object).transpose()?.into_iter().flatten() {
            let slot = object(slot)?;
            let nullable = slot.get("nullable") == Some(&Value::Bool(true));
            slots.insert(name.clone(), FxrSlotDef { nullable, default: text(slot, "default") });
        }

        let mut config_slots = BTreeMap::new();
        for (name, config) in root.get("configSlots").map(object).transpose()?.into_iter().flatten() {
            let Ok(r#type) = name.parse() else { continue };
            let slots = list(get(object(config)?, "slots")?)?;
            let slots = slots.iter().map(|slot| list(slot)?.iter().map(int).collect()).collect::<Result<_>>()?;
            config_slots.insert(r#type, slots);
        }

        Ok(Self { source: text(root, "source"), actions, enums, config_slots, slots, actions_by_type })
    }

    pub fn action(&self, r#type: i32) -> Option<&FxrActionDef> {
        self.actions.get(*self.actions_by_type.get(&r#type)?)
    }

    /// An action and what it holds in a game. None if either isn't known.
    pub fn layout(&self, r#type: i32, game: FxrGame) -> Option<(&FxrActionDef, &FxrActionLayout)> {
        let action = self.action(r#type)?;
        action.layouts.iter().find(|layout| layout.game == game && !layout.fallback).map(|layout| (action, layout))
    }

    /// The slot of a config that a type of action goes in.
    pub fn slot_of(&self, config_type: i32, action_type: i32) -> Option<usize> {
        self.config_slots.get(&config_type)?.iter().position(|slot| slot.contains(&action_type))
    }

    /// The raw word of a component of a value's default, or 0.
    pub fn default_word(&self, prop: Option<&FxrPropDef>, r#type: FxrFieldType, component: usize) -> u32 {
        match prop.and_then(|prop| prop.default.as_ref()) {
            Some(Value::Array(items)) => items.get(component).map_or(0, |item| self.word(item, r#type)),
            Some(value) => self.word(value, r#type),
            None => 0,
        }
    }

    fn word(&self, value: &Value, r#type: FxrFieldType) -> u32 {
        match value {
            Value::Bool(value) => u32::from(*value),
            Value::Number(number) => {
                let float = number.as_f64().unwrap_or(0.0);
                if matches!(r#type, FxrFieldType::Int | FxrFieldType::Bool) {
                    number.as_i64().unwrap_or(float as i64) as u32
                } else {
                    (float as f32).to_bits()
                }
            }
            Value::String(name) => {
                let Some((name, member)) = name.split_once('.') else { return 0 };
                let members = self.enums.iter().find(|e| e.name == name).map(|e| &e.members);
                match members.into_iter().flatten().find(|m| m.name == member) {
                    // Not for vectors, as in C#
                    Some(member) if r#type == FxrFieldType::Float => (member.value as f32).to_bits(),
                    Some(member) => member.value as u32,
                    None => 0,
                }
            }
            _ => 0,
        }
    }
}

impl FxrActionDef {
    pub fn prop(&self, name: &str) -> Option<&FxrPropDef> {
        self.props.iter().find(|prop| prop.name == name)
    }
}

impl FxrPropDef {
    pub fn is_unknown(&self) -> bool {
        self.name.starts_with("unk")
    }
}

impl FxrFieldSlot {
    pub fn words(&self) -> usize {
        self.r#type.words()
    }
}

impl FxrActionLayout {
    /// How many words the first list of fields has.
    pub fn words1(&self) -> usize {
        self.fields1.last().map_or(0, |slot| slot.word + slot.words())
    }

    pub fn words2(&self) -> usize {
        self.fields2.last().map_or(0, |slot| slot.word + slot.words())
    }

    /// How many words come before the known ones in the second list of fields: some Tracers of DS3 have a -2 there.
    pub fn fields2_skip(&self, action: &FxrAction) -> usize {
        let has_extra = action.r#type == 10012 && action.fields2.first() == Some(&(-2i32 as u32));
        usize::from(self.game == FxrGame::Ds3 && has_extra)
    }

    /// Whether the names can be used: the action can't have more values than are known.
    pub fn fits(&self, action: &FxrAction) -> bool {
        action.fields1.len() <= self.words1()
            && action.fields2.len() - self.fields2_skip(action) <= self.words2()
            && action.properties1.len() <= self.properties1.len()
            && action.properties2.len() <= self.properties2.len()
            && action.section10s.len() <= self.section10s.len()
    }
}

fn parse_action(value: &Map<String, Value>) -> Result<FxrActionDef> {
    let mut props = Vec::new();
    for (name, prop) in object(get(value, "props")?)? {
        let prop = object(prop)?;
        props.push(FxrPropDef {
            name: name.clone(),
            type_script_type: text(prop, "type"),
            r#enum: text(prop, "enum"),
            resource: text(prop, "resource"),
            texture_type: text(prop, "textureType"),
            argument: text(prop, "argument"),
            scale: text(prop, "scale"),
            time: text(prop, "time"),
            color: text(prop, "color"),
            components: prop.get("components").map_or(Ok(1), int)?,
            is_section10: prop.get("s10").map_or(Ok(false), bool)?,
            description: description(prop),
            default: prop.get("default").cloned(),
        });
    }

    let mut layouts = Vec::new();
    for (name, layout) in object(get(value, "games")?)? {
        let Some(game) = FxrGame::ALL.into_iter().find(|game| game.name() == name) else { continue };
        let layout = object(layout)?;
        let fallback = layout.get("fallback").map_or(Ok(false), bool)?;
        let fields = |list: &str| if fallback { Ok(Vec::new()) } else { parse_fields(get(layout, list)?) };
        let names = |list: &str| if fallback { Ok(Vec::new()) } else { parse_names(get(layout, list)?) };
        layouts.push(FxrActionLayout {
            game,
            fallback,
            fields1: fields("fields1")?,
            fields2: fields("fields2")?,
            properties1: names("properties1")?,
            properties2: names("properties2")?,
            section10s: names("section10s")?,
        });
    }

    Ok(FxrActionDef {
        r#type: int(get(value, "type")?)?,
        name: string(get(value, "name")?)?,
        slot: text(value, "slot"),
        is_appearance: bool(get(value, "isAppearance")?)?,
        is_particle: bool(get(value, "isParticle")?)?,
        description: description(value),
        props,
        layouts,
    })
}

fn parse_fields(fields: &Value) -> Result<Vec<FxrFieldSlot>> {
    let mut slots = Vec::new();
    let mut word = 0;
    for field in list(fields)? {
        let field = object(field)?;
        let r#type = FxrFieldType::deserialize(get(field, "type")?)
            .map_err(|e| Error::invalid_data(format!("FXR schema: unknown field type: {e}")))?;
        slots.push(FxrFieldSlot { name: string(get(field, "name")?)?, r#type, word });
        word += r#type.words();
    }
    Ok(slots)
}

fn parse_names(names: &Value) -> Result<Vec<String>> {
    list(names)?.iter().map(string).collect()
}

fn unexpected(expected: &str, value: &Value) -> Error {
    Error::invalid_data(format!("FXR schema: expected {expected}, not {value:.100}"))
}

fn get<'a>(value: &'a Map<String, Value>, name: &str) -> Result<&'a Value> {
    value.get(name).ok_or_else(|| Error::invalid_data(format!("FXR schema: \"{name}\" is missing")))
}

fn object(value: &Value) -> Result<&Map<String, Value>> {
    value.as_object().ok_or_else(|| unexpected("an object", value))
}

fn list(value: &Value) -> Result<&Vec<Value>> {
    value.as_array().ok_or_else(|| unexpected("a list", value))
}

fn int(value: &Value) -> Result<i32> {
    value.as_i64().and_then(|value| value.try_into().ok()).ok_or_else(|| unexpected("an int", value))
}

fn bool(value: &Value) -> Result<bool> {
    value.as_bool().ok_or_else(|| unexpected("a bool", value))
}

fn string(value: &Value) -> Result<String> {
    value.as_str().map(str::to_owned).ok_or_else(|| unexpected("a string", value))
}

/// A string that can be left out.
fn text(value: &Map<String, Value>, name: &str) -> Option<String> {
    value.get(name)?.as_str().map(str::to_owned)
}

fn description(value: &Map<String, Value>) -> Option<String> {
    text(value, "desc").map(|text| plain_links(&text))
}

/// Replaces the `{@link target}` and `{@link target text}` of JSDoc with the text, or the last part of the target.
pub fn plain_links(text: &str) -> String {
    static LINK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\{@link\s+([^\s}]+)(?:\s+([^}]*?))?\s*\}").expect("the pattern is valid"));
    LINK.replace_all(text, |link: &Captures| match link.get(2) {
        Some(shown) if !shown.is_empty() => shown.as_str().to_owned(),
        _ => link[1].rsplit('.').next().unwrap_or_default().to_owned(),
    })
    .into_owned()
}
