//! The settings of the tool and their file, the one of the C# program (`WeaponGeneratorStore.cs`).

use sb_contract::Result;
use sb_settings::settings::json::{self, Encoder};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};
use ts_rs::TS;

use crate::workflow_file::Reader;

pub(super) const FILE: &str = ".smithbox/Workflow/Weapon Generator/Weapon Generator.json";

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// The param to add rows to.
    pub param: String,
    /// So many IDs belong to one weapon. At least 1.
    pub id_block: i32,
    /// Also the rows 1 to 99 behind a weapon.
    pub upgrades: bool,
    pub existing: ExistingRows,
    pub texts: bool,
    /// Also the summary and the description.
    pub other_texts: bool,
    pub overwrite_texts: bool,
    pub learn_stats: bool,
    /// Names of fields between commas. `*` is any text, and `!` at the beginning leaves the matches out.
    pub stat_fields: String,
    /// Names of fields between commas.
    pub group_fields: String,
    pub infusions: Vec<Infusion>,
    pub(super) rest: Map<String, Json>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Infusion {
    /// Only for as long as the project is open, as those of the rules and groups.
    pub id: u32,
    pub enabled: bool,
    pub name: String,
    pub offset: i32,
    /// With `{name}` and `{infusion}`.
    pub row_name: String,
    pub title: String,
    pub rules: Vec<Rule>,
    pub(super) rest: Map<String, Json>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub id: u32,
    pub enabled: bool,
    pub field: String,
    pub op: RuleOp,
    pub value: String,
    /// The fields to add up, for [`RuleOp::ScaleFrom`], with a `+` between them.
    pub sources: String,
    /// Empty for a rule with one value.
    pub group_field: String,
    pub groups: Vec<Group>,
    pub round: bool,
    /// What share of the rows it was learned from it is right for.
    pub accuracy: Option<f64>,
    pub(super) rest: Map<String, Json>,
}

/// The value of a rule for the rows with a value in its group field.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub id: u32,
    pub key: String,
    pub value: String,
    pub(super) rest: Map<String, Json>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum RuleOp {
    #[default]
    Set,
    Add,
    Multiply,
    /// The sum of other fields times the value.
    ScaleFrom,
}

/// What becomes of a row that has the ID of a new one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum ExistingRows {
    #[default]
    Skip,
    Overwrite,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            param: "EquipParamWeapon".to_owned(),
            id_block: 10000,
            upgrades: true,
            existing: ExistingRows::Skip,
            texts: true,
            other_texts: true,
            overwrite_texts: false,
            learn_stats: false,
            stat_fields: "attackBase*, correct*, !correctType*".to_owned(),
            group_fields: "wepType, wepmotionCategory, weaponCategory".to_owned(),
            infusions: Vec::new(),
            rest: Map::new(),
        }
    }
}

impl Default for Infusion {
    fn default() -> Self {
        Self {
            id: 0,
            enabled: true,
            name: String::new(),
            offset: 100,
            row_name: "{infusion} {name}".to_owned(),
            title: "{infusion} {name}".to_owned(),
            rules: Vec::new(),
            rest: Map::new(),
        }
    }
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            id: 0,
            enabled: true,
            field: String::new(),
            op: RuleOp::Set,
            value: "0".to_owned(),
            sources: String::new(),
            group_field: String::new(),
            groups: Vec::new(),
            round: false,
            accuracy: None,
            rest: Map::new(),
        }
    }
}

impl Group {
    pub fn new(id: u32, key: String, value: String) -> Self {
        Self { id, key, value, rest: Map::new() }
    }

    fn read(reader: &mut Reader, mut rest: Map<String, Json>) -> Self {
        let key = reader.text(&mut rest, "Key").unwrap_or_default();
        let value = reader.text(&mut rest, "Value").unwrap_or_default();
        Self { id: 0, key, value, rest }
    }

    fn to_json(&self) -> Json {
        object([("Key", self.key.clone().into()), ("Value", self.value.clone().into())], &self.rest)
    }
}

fn whole(json: &Json) -> Option<i32> {
    json.as_i64()?.try_into().ok()
}

/// An enum as C# reads it: by its name in any letter case, or by its number.
fn one_of<T: Copy>(json: &Json, all: &[(&str, T)]) -> Option<T> {
    let index = match json.as_str() {
        Some(name) => all.iter().position(|(known, _)| known.eq_ignore_ascii_case(name))?,
        None => json.as_u64()?.try_into().ok()?,
    };
    all.get(index).map(|(_, value)| *value)
}

fn object<const N: usize>(known: [(&str, Json); N], rest: &Map<String, Json>) -> Json {
    let known = known.into_iter().map(|(key, value)| (key.to_owned(), value));
    Json::Object(known.chain(rest.clone()).collect())
}

impl RuleOp {
    const ALL: [(&str, Self); 4] =
        [("Set", Self::Set), ("Add", Self::Add), ("Multiply", Self::Multiply), ("ScaleFrom", Self::ScaleFrom)];
}

impl ExistingRows {
    const ALL: [(&str, Self); 2] = [("Skip", Self::Skip), ("Overwrite", Self::Overwrite)];
}

impl Rule {
    fn read(reader: &mut Reader, mut rest: Map<String, Json>) -> Self {
        let from = &mut rest;
        let new = Self::default();
        Self {
            enabled: reader.bool(from, "Enabled").unwrap_or(new.enabled),
            field: reader.text(from, "Field").unwrap_or_default(),
            op: reader.take(from, "Op", |json| one_of(json, &RuleOp::ALL)).unwrap_or_default(),
            value: reader.text(from, "Value").unwrap_or(new.value),
            sources: reader.text(from, "SourceFields").unwrap_or_default(),
            group_field: reader.text(from, "GroupField").unwrap_or_default(),
            groups: reader.list(from, "Groups", Group::read),
            round: reader.bool(from, "Round").unwrap_or_default(),
            accuracy: reader
                .take(from, "Accuracy", |json| json.is_null().then_some(None).or(json.as_f64().map(Some)))
                .flatten(),
            id: 0,
            rest,
        }
    }

    fn to_json(&self) -> Json {
        let known = [
            ("Enabled", self.enabled.into()),
            ("Field", self.field.clone().into()),
            ("Op", format!("{:?}", self.op).into()),
            ("Value", self.value.clone().into()),
            ("SourceFields", self.sources.clone().into()),
            ("GroupField", self.group_field.clone().into()),
            ("Groups", self.groups.iter().map(Group::to_json).collect()),
            ("Round", self.round.into()),
            ("Accuracy", self.accuracy.into()),
        ];
        object(known, &self.rest)
    }
}

impl Infusion {
    fn read(reader: &mut Reader, mut rest: Map<String, Json>) -> Self {
        let from = &mut rest;
        let new = Self::default();
        Self {
            enabled: reader.bool(from, "Enabled").unwrap_or(new.enabled),
            name: reader.text(from, "Name").unwrap_or_default(),
            offset: reader.take(from, "IdOffset", whole).unwrap_or(new.offset),
            row_name: reader.text(from, "RowNameTemplate").unwrap_or(new.row_name),
            title: reader.text(from, "FmgTitleTemplate").unwrap_or(new.title),
            rules: reader.list(from, "Rules", Rule::read),
            id: 0,
            rest,
        }
    }

    fn to_json(&self) -> Json {
        let known = [
            ("Enabled", self.enabled.into()),
            ("Name", self.name.clone().into()),
            ("IdOffset", self.offset.into()),
            ("RowNameTemplate", self.row_name.clone().into()),
            ("FmgTitleTemplate", self.title.clone().into()),
            ("Rules", self.rules.iter().map(Rule::to_json).collect()),
        ];
        object(known, &self.rest)
    }
}

impl Settings {
    pub(crate) fn read(reader: &mut Reader, mut rest: Map<String, Json>) -> Self {
        let from = &mut rest;
        let new = Self::default();
        // C# writes null for these when an older version did, and then takes the default
        let or_default =
            |json: &Json| json.is_null().then_some(None).or(json.as_str().map(|text| Some(text.to_owned())));
        Self {
            param: reader.text(from, "ParamName").unwrap_or(new.param),
            id_block: reader.take(from, "IdBlock", whole).unwrap_or(new.id_block),
            upgrades: reader.bool(from, "IncludeUpgradeRows").unwrap_or(new.upgrades),
            existing: reader.take(from, "ExistingMode", |json| one_of(json, &ExistingRows::ALL)).unwrap_or_default(),
            texts: reader.bool(from, "GenerateFmg").unwrap_or(new.texts),
            other_texts: reader.bool(from, "CopyOtherTextSlots").unwrap_or(new.other_texts),
            overwrite_texts: reader.bool(from, "OverwriteFmg").unwrap_or(new.overwrite_texts),
            learn_stats: reader.bool(from, "LearnStatRules").unwrap_or(new.learn_stats),
            stat_fields: reader.take(from, "StatFields", or_default).flatten().unwrap_or(new.stat_fields),
            group_fields: reader.take(from, "GroupFields", or_default).flatten().unwrap_or(new.group_fields),
            infusions: reader.list(from, "Infusions", Infusion::read),
            rest,
        }
    }

    /// As `JsonSerializer` writes them, with the same bytes.
    pub fn to_json(&self) -> Result<String> {
        let known = [
            ("ParamName", self.param.clone().into()),
            ("IdBlock", self.id_block.into()),
            ("IncludeUpgradeRows", self.upgrades.into()),
            ("ExistingMode", format!("{:?}", self.existing).into()),
            ("GenerateFmg", self.texts.into()),
            ("CopyOtherTextSlots", self.other_texts.into()),
            ("OverwriteFmg", self.overwrite_texts.into()),
            ("LearnStatRules", self.learn_stats.into()),
            ("StatFields", self.stat_fields.clone().into()),
            ("GroupFields", self.group_fields.clone().into()),
            ("Infusions", self.infusions.iter().map(Infusion::to_json).collect()),
        ];
        json::to_string(&object(known, &self.rest), Encoder::Default)
    }

    /// The settings in a file. What can't be read is left out.
    pub fn from_json(text: &str) -> Result<Self> {
        let mut reader = Reader { is_damaged: false };
        let object = reader.object(json::from_str(text)?);
        Ok(object.map(|object| Self::read(&mut reader, object)).unwrap_or_default())
    }

    /// Gives an id to everything that has none.
    pub fn number(&mut self, mut new_id: impl FnMut() -> u32) {
        let mut number = |id: &mut u32| {
            if *id == 0 {
                *id = new_id();
            }
        };
        for infusion in &mut self.infusions {
            number(&mut infusion.id);
            for rule in &mut infusion.rules {
                number(&mut rule.id);
                rule.groups.iter_mut().for_each(|group| number(&mut group.id));
            }
        }
    }
}
