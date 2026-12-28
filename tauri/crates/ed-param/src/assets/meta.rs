//! `Param Meta/*.xml`: what Smithbox knows about the fields of a param beyond its paramdef.

use std::collections::HashMap;

use indexmap::IndexMap;
use roxmltree::{Document, Node, ParsingOptions};
use sb_io::{Error, Result};
use sb_params::{parse_integer, xml_text, ParamDef};
use serde::Serialize;

const XML_VERSION: i32 = 0;

/// The files with the texts of the maps in Dark Souls II, for fields with `MapFmgRef`.
pub const MAP_FMGS: [&str; 25] = [
    "m10_02_00_00",
    "m10_04_00_00",
    "m10_10_00_00",
    "m10_14_00_00",
    "m10_15_00_00",
    "m10_16_00_00",
    "m10_17_00_00",
    "m10_18_00_00",
    "m10_19_00_00",
    "m10_23_00_00",
    "m10_25_00_00",
    "m10_27_00_00",
    "m10_29_00_00",
    "m10_31_00_00",
    "m10_32_00_00",
    "m10_33_00_00",
    "m10_34_00_00",
    "m20_10_00_00",
    "m20_11_00_00",
    "m20_21_00_00",
    "m20_24_00_00",
    "m50_35_00_00",
    "m50_36_00_00",
    "m50_37_00_00",
    "m50_38_00_00",
];

/// About a whole param. Every paramdef has one, which is empty when there is no file.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParamMeta {
    /// The inline `Enums/Enum` tables in definition order. The DokuWiki
    /// exporter uses their original labels independently of project enums.
    #[serde(skip)]
    pub inline_enums: IndexMap<String, IndexMap<String, String>>,
    pub wiki: String,
    /// The localization key of a note above the fields, such as "the game doesn't read this param". Empty for none.
    pub notice: String,
    /// The name of a [`FieldLayout`](super::FieldLayout), or empty.
    pub field_layout: String,
    /// How many rows make a group, such as the infusions of a weapon.
    pub block_size: i32,
    /// The ID the groups begin at.
    pub block_start: i32,
    /// Rows whose IDs follow each other belong together.
    pub consecutive_ids: bool,
    /// The last digits of a reference to this param, up to this value minus one, are an offset.
    pub offset_size: i32,
    /// Added to references to this param.
    pub fixed_offset: i32,
    /// Row 0 stands for nothing.
    pub row0_dummy: bool,
    /// The order to show the fields in, `-` for a line between them.
    pub alternate_order: Option<Vec<String>>,
    pub calc_correct: Option<CalcCorrectDef>,
    pub soul_cost: Option<SoulCostDef>,
    pub color_editors: Vec<ColorEditor>,
    /// Names for params that share this type.
    pub display_names: Vec<DisplayName>,
    /// One for each field of the paramdef, in its order. [`Column::field_index`](sb_params::Column::field_index) is the index.
    pub fields: Vec<FieldMeta>,
    #[serde(skip)]
    by_name: HashMap<String, usize>,
}

/// About one field.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldMeta {
    pub default_value: Option<String>,
    /// Params that the value is a row of.
    pub refs: Vec<ParamRef>,
    /// Fields with the same name here share their values, in any param.
    pub virtual_ref: Option<String>,
    pub fmg_refs: Vec<FmgRef>,
    pub fmg_ref_role: Option<String>,
    /// [`MAP_FMGS`], or nothing.
    pub map_fmg_refs: &'static [&'static str],
    pub ext_refs: Vec<ExtRef>,
    /// The name of a [`FieldReferenceGroup`](super::FieldReferenceGroup).
    pub ref_group: Option<String>,
    /// A map tile of Nightreign.
    pub tile_ref: Option<String>,
    /// The name of an [`IconConfiguration`](super::IconConfiguration).
    pub icon_config: Option<String>,
    /// The key of a [`ParamEnum`](super::ParamEnum).
    pub enum_name: Option<String>,
    pub is_bool: bool,
    pub is_padding: bool,
    pub is_obsolete: bool,
    pub is_inverted_percentage: bool,
    /// A line is drawn below the field.
    pub has_separator: bool,
    pub particle_alias: bool,
    pub sound_alias: bool,
    pub cutscene_alias: bool,
    pub character_alias: bool,
    pub flag_alias: Option<Alias>,
    pub movie_alias: Option<Alias>,
    pub param_field_offset: Option<String>,
    /// The references a deep copy moves along.
    pub deep_copy_targets: Vec<String>,
}

/// A row of another param: `NpcParam`, `ItemLotParam+100` or `Bullet(refCategory=1)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParamRef {
    pub param: String,
    pub offset: i32,
    pub condition: Option<RefCondition>,
}

/// A text, in the same form as [`ParamRef`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FmgRef {
    pub fmg: String,
    pub offset: i32,
    pub condition: Option<RefCondition>,
}

/// The reference only counts when another field of the row has this value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefCondition {
    pub field: String,
    pub value: i32,
}

/// A file of the game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtRef {
    pub name: String,
    pub paths: Vec<String>,
}

/// The value has a name in an alias list, perhaps only when another field has a certain value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Alias {
    pub condition: Option<AliasCondition>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AliasCondition {
    pub field: String,
    pub value: String,
}

/// The fields that make a curve.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalcCorrectDef {
    pub stage_max_val: Vec<String>,
    pub stage_max_grow_val: Vec<String>,
    /// `None` for the curve of FCS params in Armored Core VI.
    pub adj_point_max_grow_val: Option<Vec<String>>,
    pub fcs_max_dist: Option<String>,
}

/// The fields that make the curve of the souls a level costs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoulCostDef {
    pub init_inclination_soul: String,
    pub adjustment_value: String,
    pub boundary_inclination_soul: String,
    pub boundary_value: String,
    pub cost_row: i32,
    pub max_level: i32,
}

/// Fields that make a colour, shown below one of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorEditor {
    pub name: String,
    /// Separated by commas.
    pub fields: String,
    pub placed_field: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayName {
    pub param: String,
    pub name: String,
}

impl ParamMeta {
    /// For a paramdef without a file.
    pub fn blank(def: &ParamDef) -> Self {
        let mut by_name = HashMap::with_capacity(def.fields.len());
        for (index, field) in def.fields.iter().enumerate() {
            by_name.entry(field.internal_name.clone()).or_insert(index);
        }
        Self { fields: vec![FieldMeta::default(); def.fields.len()], by_name, ..Self::default() }
    }

    /// Also gives what is wrong with single elements, which are left out.
    pub fn from_xml(data: &[u8], def: &ParamDef) -> Result<(Self, Vec<Error>)> {
        let text = xml_text(data)?;
        let options = ParsingOptions { allow_dtd: true, ..ParsingOptions::default() };
        let xml = Document::parse_with_options(&text, options)
            .map_err(|error| Error::invalid_data(format!("It is not valid XML: {error}")))?;
        let root = xml.root_element();
        if root.tag_name().name() != "PARAMMETA" {
            return Err(Error::invalid_data("There is no element PARAMMETA."));
        }
        let version: i32 = match attribute(root, "XmlVersion") {
            Some(text) => parse_integer(&text)?,
            None => return Err(Error::invalid_data("There is no attribute XmlVersion.")),
        };
        if version != XML_VERSION {
            let message = format!("XML version mismatch. Current version: {XML_VERSION}, file version: {version}");
            return Err(Error::invalid_data(message));
        }

        let mut meta = Self::blank(def);
        if let Some(node) = children(root, "Self").next() {
            meta.read_self(node)?;
        }
        for node in grandchildren(root, "Enums", "Enum") {
            let name = attribute(node, "Name").unwrap_or_default();
            let options = children(node, "Option")
                .filter_map(|item| Some((attribute(item, "Value")?, attribute(item, "Name")?)))
                .collect();
            meta.inline_enums.insert(name, options);
        }
        meta.color_editors = grandchildren(root, "ColorEdit", "ColorEditor")
            .map(|node| ColorEditor {
                name: attribute(node, "Name").unwrap_or_default(),
                fields: attribute(node, "Fields").unwrap_or_default(),
                placed_field: attribute(node, "PlacedField").unwrap_or_default(),
            })
            .collect();
        meta.display_names = grandchildren(root, "DisplayNames", "NameEntry")
            .map(|node| DisplayName {
                param: attribute(node, "Param").unwrap_or_default(),
                name: attribute(node, "Name").unwrap_or_default(),
            })
            .collect();

        // Of fields with the same name, which exist in different versions of the game, each takes the next element
        let mut elements: HashMap<&str, Vec<Node>> = HashMap::new();
        for node in children(root, "Field").flat_map(|node| node.children()).filter(is_plain) {
            elements.entry(node.tag_name().name()).or_default().push(node);
        }
        let mut used: HashMap<String, usize> = HashMap::new();
        let mut problems = Vec::new();
        for (field, result) in def.fields.iter().zip(&mut meta.fields) {
            let name = element_name(&field.internal_name);
            let nodes = elements.get(name.as_str());
            let nth = used.entry(name).or_default();
            let node = nodes.and_then(|nodes| nodes.get(*nth));
            *nth += 1;
            let Some(node) = node else { continue };
            match FieldMeta::read(*node) {
                Ok(read) => *result = read,
                Err(error) => problems.push(Error::invalid_data(format!("{}: {error}", field.internal_name))),
            }
        }
        Ok((meta, problems))
    }

    fn read_self(&mut self, node: Node) -> Result<()> {
        let text = |name| attribute(node, name);
        let number = |name| text(name).map_or(Ok(0), |text| parse_integer(&text));
        self.wiki = text("Wiki").unwrap_or_default();
        self.notice = text("Notice").unwrap_or_default();
        self.field_layout = text("FieldLayout").unwrap_or_default();
        self.block_size = number("BlockSize")?;
        self.block_start = number("BlockStart")?;
        self.consecutive_ids = node.has_attribute("ConsecutiveIDs");
        self.offset_size = number("OffsetSize")?;
        self.fixed_offset = number("FixedOffset")?;
        self.row0_dummy = node.has_attribute("Row0Dummy");
        self.alternate_order = text("AlternativeOrder").map(|order| {
            let order = order.replace(['\r', '\n'], "");
            order.split(',').filter(|name| !name.is_empty()).map(|name| name.trim().to_owned()).collect()
        });
        self.calc_correct = text("CalcCorrectDef").map(|text| CalcCorrectDef::parse(&text));
        self.soul_cost = text("SoulCostDef").map(|text| SoulCostDef::parse(&text)).transpose()?;
        Ok(())
    }

    /// The first field with that internal name.
    pub fn field(&self, name: &str) -> Option<&FieldMeta> {
        self.fields.get(*self.by_name.get(name)?)
    }
}

impl FieldMeta {
    fn read(node: Node) -> Result<Self> {
        let text = |name| attribute(node, name);
        let has = |name| node.has_attribute(name);
        let list = |name| text(name).map(|text| text.split(',').map(str::to_owned).collect::<Vec<_>>());
        Ok(Self {
            default_value: text("DefaultValue"),
            // C# keeps an empty one, which refers to nothing
            refs: list("Refs")
                .unwrap_or_default()
                .iter()
                .filter(|text| !text.is_empty())
                .map(|text| ParamRef::parse(text))
                .collect::<Result<_>>()?,
            virtual_ref: text("VRef"),
            fmg_refs: list("FmgRef")
                .unwrap_or_default()
                .iter()
                .map(|text| FmgRef::parse(text))
                .collect::<Result<_>>()?,
            fmg_ref_role: text("FmgRefRoleOverride"),
            map_fmg_refs: if has("MapFmgRef") { &MAP_FMGS } else { &[] },
            ext_refs: text("ExtRefs").map_or_else(Vec::new, |text| text.split(';').map(ExtRef::parse).collect()),
            ref_group: text("RefGroup"),
            tile_ref: text("TileRef"),
            icon_config: text("IconConfig"),
            enum_name: text("ProjectEnum").or_else(|| text("Enum")),
            is_bool: has("IsBool"),
            is_padding: has("Padding"),
            is_obsolete: has("Obsolete"),
            is_inverted_percentage: has("IsInvertedPercentage"),
            has_separator: has("Separator"),
            particle_alias: has("ParticleAlias"),
            sound_alias: has("SoundAlias"),
            cutscene_alias: has("CutsceneAlias"),
            character_alias: has("CharacterAlias"),
            flag_alias: text("FlagAlias").map(|text| Alias::parse(&text)).transpose()?,
            movie_alias: text("MovieAlias").map(|text| Alias::parse(&text)).transpose()?,
            param_field_offset: text("ParamFieldOffset"),
            deep_copy_targets: list("DeepCopyTarget").unwrap_or_default(),
        })
    }
}

impl ParamRef {
    pub fn parse(text: &str) -> Result<Self> {
        let (param, offset, condition) = reference(text)?;
        Ok(Self { param, offset, condition })
    }
}

impl FmgRef {
    pub fn parse(text: &str) -> Result<Self> {
        let (fmg, offset, condition) = reference(text)?;
        Ok(Self { fmg, offset, condition })
    }
}

/// `name+offset(field=value)`
fn reference(text: &str) -> Result<(String, i32, Option<RefCondition>)> {
    let (target, condition) = match text.split_once('(') {
        Some((target, condition)) => (target.trim(), condition.trim().strip_suffix(')')),
        None => (text.trim(), None),
    };
    let (name, offset) = match target.split_once('+') {
        Some((name, offset)) => (name, parse_integer(offset)?),
        None => (target, 0),
    };
    let condition = condition.map(|condition| {
        let (field, value) = condition.split_once('=').ok_or_else(|| no_value(condition))?;
        Ok::<_, Error>(RefCondition { field: field.trim().to_owned(), value: parse_integer(value)? })
    });
    Ok((name.to_owned(), offset, condition.transpose()?))
}

fn no_value(condition: &str) -> Error {
    Error::invalid_data(format!("The condition \"{condition}\" has no value."))
}

impl ExtRef {
    fn parse(text: &str) -> Self {
        let mut parts = text.split(',').map(str::to_owned);
        Self { name: parts.next().unwrap_or_default(), paths: parts.collect() }
    }
}

impl Alias {
    fn parse(text: &str) -> Result<Self> {
        if text.is_empty() {
            return Ok(Self { condition: None });
        }
        let mut parts = text.split('=').map(str::to_owned);
        match (parts.next(), parts.next()) {
            (Some(field), Some(value)) => Ok(Self { condition: Some(AliasCondition { field, value }) }),
            _ => Err(no_value(text)),
        }
    }
}

impl CalcCorrectDef {
    fn parse(text: &str) -> Self {
        let parts: Vec<String> = text.split(',').map(str::to_owned).collect();
        let is_fcs = parts.len() == 11;
        // C# fails when the count isn't one it expects; here the last list is shorter then
        let length = if is_fcs { 5 } else { (parts.len() + 1) / 3 };
        let part = |n: usize, count: usize| parts.iter().skip(n * length).take(count).cloned().collect();
        Self {
            stage_max_val: part(0, length),
            stage_max_grow_val: part(1, length),
            adj_point_max_grow_val: (!is_fcs).then(|| part(2, length.saturating_sub(1))),
            fcs_max_dist: parts.get(10).filter(|_| is_fcs).cloned(),
        }
    }
}

impl SoulCostDef {
    fn parse(text: &str) -> Result<Self> {
        let parts: Vec<&str> = text.split(',').collect();
        let [soul, adjustment, boundary_soul, boundary, row, level, ..] = parts[..] else {
            return Err(Error::invalid_data("SoulCostDef needs six values."));
        };
        Ok(Self {
            init_inclination_soul: soul.to_owned(),
            adjustment_value: adjustment.to_owned(),
            boundary_inclination_soul: boundary_soul.to_owned(),
            boundary_value: boundary.to_owned(),
            cost_row: parse_integer(row)?,
            max_level: parse_integer(level)?,
        })
    }
}

/// `FixName`: the name of the element for a field.
fn element_name(field: &str) -> String {
    let mut name: String = field.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        name.insert(0, '_');
    }
    name
}

fn is_plain(node: &Node) -> bool {
    node.is_element() && node.tag_name().namespace().is_none()
}

fn children<'a, 'i: 'a>(node: Node<'a, 'i>, name: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children().filter(move |node| is_plain(node) && node.tag_name().name() == name)
}

fn grandchildren<'a, 'i: 'a>(
    node: Node<'a, 'i>,
    parent: &'static str,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'i>> {
    children(node, parent).flat_map(move |node| children(node, name))
}

/// The value with its line breaks and tabs, which the XML standard makes spaces and .NET keeps.
fn attribute(node: Node, name: &str) -> Option<String> {
    let attribute = node.attribute_node(name)?;
    let source = node.document().input_text().get(attribute.range()).unwrap_or_default();
    if !source.contains(['\n', '\r', '\t']) {
        return Some(attribute.value().to_owned());
    }
    let escaped = source.replace('\n', "&#10;").replace('\r', "&#13;").replace('\t', "&#9;");
    // Around the = they are only space
    let quote = escaped.find(['"', '\''])?;
    let element = format!("<a v={}/>", &escaped[quote..]);
    let kept = Document::parse(&element).ok().and_then(|xml| Some(xml.root_element().attribute("v")?.to_owned()));
    Some(kept.unwrap_or_else(|| attribute.value().to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_enums_keep_first_position_and_last_label_per_value() {
        let xml = br#"<PARAMMETA XmlVersion="0"><Enums><Enum Name="Action">
            <Option Value="7" Name="A"/><Option Value="2" Name="B"/>
            <Option Name="Missing"/><Option Value="7" Name="C &amp; D"/>
        </Enum></Enums></PARAMMETA>"#;
        let (meta, _) = ParamMeta::from_xml(xml, &ParamDef::default()).unwrap();
        let options = &meta.inline_enums["Action"];
        assert_eq!(options.keys().collect::<Vec<_>>(), ["7", "2"]);
        assert_eq!(options["7"], "C & D");
    }

    #[test]
    fn names_of_elements() {
        assert_eq!(element_name("pad [2]"), "pad2");
        assert_eq!(element_name("0x10_値"), "_0x10_");
        assert_eq!(element_name("値"), "");
    }

    #[test]
    fn wrong_curves_dont_panic() {
        for text in ["", ",", "a,b,c", "a,b,c,d,e,f,g,h,i,j,k", "a,b,c,d,e,f,g,h,i,j,k,l"] {
            CalcCorrectDef::parse(text);
        }
        assert!(SoulCostDef::parse("a,b,c,d,5").is_err());
    }
}
