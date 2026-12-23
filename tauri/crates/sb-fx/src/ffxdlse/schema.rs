use super::{ConstantValue, FfxDlse, FxEffect, Param, ParamList, StreamFormat};
use indexmap::IndexMap;
use sb_io::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The games whose effects the schema describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FfxGame {
    DES,
    DS2,
    DS2S,
    DS1,
    DS1R,
    BB,
}

/// Names and layouts of the actions, from `ffx_schema.json`. Value types have the numbers of DS2; `scheme_type`
/// translates those of a DES file.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct FfxSchema {
    pub value_types: IndexMap<i32, ValueTypeDef>,
    /// The type in DS2 for each one in DES.
    pub des_value_types: IndexMap<i32, i32>,
    /// The names of the evaluatables by opcode.
    pub evaluators: IndexMap<i32, Option<String>>,
    pub actions: IndexMap<i32, ActionDef>,
    /// Named int values. An enum has one entry per game if the values differ ("BlendMode_DS2").
    pub enums: IndexMap<String, EnumDef>,
    /// The param lists of the effect itself, "effect1" and "effect2".
    pub effect_params: IndexMap<String, ActionDef>,
    /// Template effects by ID. The params of a call to one are the template's arguments.
    pub node_types: IndexMap<i32, ActionDef>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ValueTypeDef {
    /// The number in DS2.
    pub id: i32,
    pub name: Option<String>,
    /// What the param holds: int, float, tick, rgba, floatSequence, effectCall, ref and so on.
    pub kind: Option<String>,
    pub source: Option<String>,
    pub desc: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ActionDef {
    /// The action ID, or "effect1" or "effect2".
    pub key: String,
    /// -1 for the param lists of the effect.
    pub id: i32,
    pub name: String,
    pub category: String,
    pub source: Option<String>,
    pub desc: Option<String>,
    pub games: IndexMap<FfxGame, ActionLayout>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ActionLayout {
    /// Every number of params the original files have.
    pub param_counts: Vec<i32>,
    /// As many as the largest count.
    pub params: Vec<ParamDef>,
    /// The layouts of param counts that don't just have the first of `params`, by count.
    pub variants: IndexMap<i32, LayoutVariant>,
}

/// With this many params, those from `from` on are described here.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct LayoutVariant {
    pub count: i32,
    pub from: i32,
    pub params: Vec<ParamDef>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ParamDef {
    pub index: i32,
    pub name: Option<String>,
    /// The types found here, with their numbers in the file.
    pub types: Vec<i32>,
    /// The lowest constant value found.
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// The constant values found, if there were only a few.
    pub seen: Option<Vec<f64>>,
    pub desc: Option<String>,
    /// The unit of the value if it isn't the usual one, such as "radians" for an angle.
    pub unit: Option<String>,
    /// The key in `FfxSchema::enums`.
    #[serde(rename = "enum")]
    pub enum_name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct EnumDef {
    pub name: String,
    pub desc: Option<String>,
    pub members: Vec<EnumMemberDef>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct EnumMemberDef {
    pub name: String,
    pub value: i32,
    pub desc: Option<String>,
}

/// The layout for one number of params.
#[derive(Debug, Clone, Copy)]
pub struct Slots<'a> {
    pub param_counts: &'a [i32],
    shared: &'a [ParamDef],
    tail: &'a [ParamDef],
}

impl<'a> Slots<'a> {
    pub fn len(&self) -> usize {
        self.shared.len() + self.tail.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, index: usize) -> Option<&'a ParamDef> {
        self.iter().nth(index)
    }

    pub fn iter(&self) -> impl Iterator<Item = &'a ParamDef> {
        self.shared.iter().chain(self.tail)
    }
}

impl ActionLayout {
    pub fn for_count(&self, count: usize) -> Slots<'_> {
        let variant = i32::try_from(count).ok().and_then(|count| self.variants.get(&count));
        let (shared, tail) = match variant {
            Some(variant) => {
                let from = usize::try_from(variant.from).unwrap_or(0).min(self.params.len());
                (&self.params[..from], variant.params.as_slice())
            }
            None => (self.params.as_slice(), [].as_slice()),
        };
        Slots { param_counts: &self.param_counts, shared, tail }
    }
}

impl FfxGame {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "DES" => Self::DES,
            "DS2" => Self::DS2,
            "DS2S" => Self::DS2S,
            "DS1" => Self::DS1,
            "DS1R" => Self::DS1R,
            "BB" => Self::BB,
            _ => return None,
        })
    }

    /// The game of a file. DS2 stands for DS2S as well, whose files don't differ.
    pub fn of(ffx: &FfxDlse) -> Self {
        match ffx.format {
            StreamFormat::DES => Self::DES,
            StreamFormat::DS2 => Self::DS2,
        }
    }
}

impl FfxSchema {
    pub fn parse(json: &str) -> Result<Self> {
        let json = json.strip_prefix('\u{FEFF}').unwrap_or(json);
        let root: Value = serde_json::from_str(json).map_err(|e| Error::invalid_data(e.to_string()))?;
        let root = object(&root)?;
        let mut schema = Self::default();
        for (key, value) in section(root, "valueTypes")? {
            let def = ValueTypeDef {
                id: id(key)?,
                name: text(value, "name"),
                kind: text(value, "kind"),
                source: text(value, "source"),
                desc: text(value, "desc"),
            };
            schema.value_types.insert(def.id, def);
        }
        for (key, value) in section(root, "desValueTypes")? {
            schema.des_value_types.insert(id(key)?, int(value)?);
        }
        for (key, value) in section(root, "evaluators")? {
            schema.evaluators.insert(id(key)?, text(value, "name"));
        }
        for (key, value) in section(root, "actions")? {
            schema.actions.insert(id(key)?, ActionDef::parse(key, value)?);
        }
        for (key, value) in section(root, "nodeTypes")? {
            schema.node_types.insert(id(key)?, ActionDef::parse(key, value)?);
        }
        for (key, value) in section(root, "effectParams")? {
            schema.effect_params.insert(key.clone(), ActionDef::parse(key, value)?);
        }
        for (key, value) in section(root, "enums")? {
            let mut def = EnumDef { name: key.clone(), desc: text(value, "desc"), members: Vec::new() };
            for (name, member) in section(object(value)?, "members")? {
                if let Some(number) = object(member)?.get("value") {
                    if !number.is_number() {
                        return Err(unexpected("a number", number));
                    }
                    if let Ok(value) = int(number) {
                        def.members.push(EnumMemberDef { name: name.clone(), value, desc: text(member, "desc") });
                    }
                }
            }
            schema.enums.insert(key.clone(), def);
        }
        Ok(schema)
    }

    /// The number in DS2 of a param type in a file.
    pub fn scheme_type(&self, file_type: i32, game: FfxGame) -> i32 {
        match self.des_value_types.get(&file_type) {
            Some(&scheme_type) if game == FfxGame::DES => scheme_type,
            _ => file_type,
        }
    }

    pub fn value_type(&self, file_type: i32, game: FfxGame) -> Option<&ValueTypeDef> {
        self.value_types.get(&self.scheme_type(file_type, game))
    }

    pub fn layout(&self, action_id: i32, game: FfxGame) -> Option<&ActionLayout> {
        self.actions.get(&action_id)?.games.get(&game)
    }

    pub fn node_layout(&self, effect_id: i32, game: FfxGame) -> Option<&ActionLayout> {
        self.node_types.get(&effect_id)?.games.get(&game)
    }
}

impl ActionDef {
    fn parse(key: &str, value: &Value) -> Result<Self> {
        let mut def = Self {
            key: key.to_owned(),
            id: key.parse().unwrap_or(-1),
            name: text(value, "name").unwrap_or_else(|| key.to_owned()),
            category: text(value, "category").unwrap_or_default(),
            source: text(value, "source"),
            desc: text(value, "desc"),
            games: IndexMap::new(),
        };
        // A game that only names another one has its layout
        let mut aliases = Vec::new();
        for (name, layout) in section(object(value)?, "games")? {
            let Some(game) = FfxGame::from_name(name) else { continue };
            if let Value::String(base) = layout {
                aliases.extend(FfxGame::from_name(base).map(|base| (game, base)));
            } else {
                def.games.insert(game, ActionLayout::parse(object(layout)?)?);
            }
        }
        for (game, base) in aliases {
            if let Some(layout) = def.games.get(&base).cloned() {
                def.games.insert(game, layout);
            }
        }
        Ok(def)
    }
}

impl ActionLayout {
    fn parse(layout: &Map<String, Value>) -> Result<Self> {
        let mut variants = IndexMap::new();
        if let Some(Value::Object(values)) = layout.get("variants") {
            for (key, value) in values {
                let Ok(count) = key.parse::<i32>() else { continue };
                let value = object(value)?;
                let Some(from) = value.get("from") else { continue };
                let from = int(from)?;
                variants.insert(count, LayoutVariant { count, from, params: ParamDef::parse_list(value, from)? });
            }
        }
        Ok(Self {
            param_counts: list(layout, "paramCounts", int)?.unwrap_or_default(),
            params: ParamDef::parse_list(layout, 0)?,
            variants,
        })
    }
}

impl ParamDef {
    fn parse_list(parent: &Map<String, Value>, first_index: i32) -> Result<Vec<Self>> {
        let mut index = first_index;
        let params = list(parent, "params", |value| {
            let param = object(value)?;
            let def = Self {
                index,
                name: text(value, "name"),
                types: list(param, "types", int)?.unwrap_or_default(),
                min: param.get("min").map(double).transpose()?,
                max: param.get("max").map(double).transpose()?,
                seen: list(param, "seen", double)?,
                desc: text(value, "desc"),
                unit: text(value, "unit"),
                enum_name: text(value, "enum"),
            };
            index = index.wrapping_add(1);
            Ok(def)
        })?;
        Ok(params.unwrap_or_default())
    }
}

fn unexpected(expected: &str, value: &Value) -> Error {
    let mut found = value.to_string();
    if let Some((end, _)) = found.char_indices().nth(60) {
        found.truncate(end);
        found.push_str("...");
    }
    Error::invalid_data(format!("Expected {expected} in the schema, but found {found}"))
}

fn object(value: &Value) -> Result<&Map<String, Value>> {
    value.as_object().ok_or_else(|| unexpected("an object", value))
}

/// The members of an object in the parent, if it has one of that name.
fn section<'a>(parent: &'a Map<String, Value>, name: &str) -> Result<impl Iterator<Item = (&'a String, &'a Value)>> {
    Ok(parent.get(name).map(object).transpose()?.into_iter().flatten())
}

fn list<T>(parent: &Map<String, Value>, name: &str, read: impl FnMut(&Value) -> Result<T>) -> Result<Option<Vec<T>>> {
    let Some(value) = parent.get(name) else { return Ok(None) };
    let items = value.as_array().ok_or_else(|| unexpected("a list", value))?;
    items.iter().map(read).collect::<Result<_>>().map(Some)
}

fn id(key: &str) -> Result<i32> {
    key.parse().map_err(|_| Error::invalid_data(format!("Expected an ID in the schema, but found {key}")))
}

fn int(value: &Value) -> Result<i32> {
    value.as_i64().and_then(|v| i32::try_from(v).ok()).ok_or_else(|| unexpected("an int", value))
}

fn double(value: &Value) -> Result<f64> {
    value.as_f64().ok_or_else(|| unexpected("a number", value))
}

fn text(value: &Value, name: &str) -> Option<String> {
    Some(value.get(name)?.as_str()?.to_owned())
}

/// The params of an action or effect, with their names and types from the schema.
#[derive(Debug, Clone, Copy)]
pub struct ActionView<'a> {
    pub schema: &'a FfxSchema,
    pub game: FfxGame,
    pub def: Option<&'a ActionDef>,
    /// The layout for as many params as the list has.
    pub slots: Option<Slots<'a>>,
    pub list: &'a ParamList,
}

impl<'a> ActionView<'a> {
    /// The params of an action, or of a call to one.
    pub fn new(schema: &'a FfxSchema, game: FfxGame, action_id: i32, list: &'a ParamList) -> Self {
        Self::with_def(schema, game, schema.actions.get(&action_id), list)
    }

    /// The effect's own params: the second list if `second` is set.
    pub fn for_effect(schema: &'a FfxSchema, game: FfxGame, effect: &'a FxEffect, second: bool) -> Self {
        let (key, list) = if second { ("effect2", &effect.param_list2) } else { ("effect1", &effect.param_list1) };
        Self::with_def(schema, game, schema.effect_params.get(key), list)
    }

    fn with_def(schema: &'a FfxSchema, game: FfxGame, def: Option<&'a ActionDef>, list: &'a ParamList) -> Self {
        let slots = def.and_then(|def| def.games.get(&game)).map(|layout| layout.for_count(list.params.len()));
        Self { schema, game, def, slots, list }
    }

    /// Whether the schema describes these params. If not, its names can't be relied on.
    pub fn fits(&self) -> bool {
        self.misfit().is_none()
    }

    /// Why the schema doesn't describe these params.
    pub fn misfit(&self) -> Option<String> {
        if self.def.is_none() {
            return Some("unknown action".to_owned());
        }
        let Some(slots) = self.slots else { return Some(format!("no layout for {:?}", self.game)) };
        let count = self.list.params.len();
        if !slots.param_counts.iter().any(|&c| usize::try_from(c) == Ok(count)) {
            let counts: Vec<String> = slots.param_counts.iter().map(i32::to_string).collect();
            return Some(format!("{count} params, schema has {}", counts.join("/")));
        }
        let mut defs = slots.iter();
        self.list.params.iter().enumerate().find_map(|(i, param)| {
            let known = defs.next().is_some_and(|def| def.types.contains(&param.file_type()));
            (!known).then(|| format!("param {i} type {} not in schema", param.file_type()))
        })
    }

    pub fn param_def(&self, index: usize) -> Option<&'a ParamDef> {
        self.slots?.get(index)
    }

    /// The name of the param, or "param00" if it has none.
    pub fn name_of(&self, index: usize) -> String {
        let name = self.param_def(index).and_then(|def| def.name.clone());
        name.unwrap_or_else(|| format!("param{index:02}"))
    }

    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.slots?.iter().take(self.list.params.len()).position(|def| def.name.as_deref() == Some(name))
    }

    pub fn get(&self, name: &str) -> Option<&'a Param> {
        self.list.params.get(self.index_of(name)?)
    }

    pub fn type_of(&self, index: usize) -> Option<&'a ValueTypeDef> {
        self.schema.value_type(self.list.params.get(index)?.file_type(), self.game)
    }

    pub fn value(&self, name: &str) -> Option<ConstantValue> {
        self.get(name)?.constant()
    }
}
