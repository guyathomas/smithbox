//! `Assets/MSB/<game>/Meta/<list>/<type>.xml`: what the fields of a type mean.

use std::collections::HashMap;
use std::sync::Arc;

use indexmap::IndexMap;
use roxmltree::{Document, Node};
use sb_contract::{AppError, Result};
use sb_settings::json;

const XML_VERSION: i32 = 0;
/// Far more than any file has, and few enough for the parser, which is recursive.
const MAX_OPEN_TAGS: usize = 500;

/// A file (`MapEntityPropertyMeta`).
#[derive(Debug, Default)]
pub struct TypeMeta {
    pub wiki: String,
    pub fields: HashMap<String, FieldMeta>,
}

/// What is known about a field (`MapEntityPropertyFieldMeta`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FieldMeta {
    /// The name to show instead of the field's own.
    pub alt_name: Option<String>,
    /// The description. Can be empty.
    pub wiki: String,
    /// The params that the value is a row of. [`params`](Self::params) has their full names.
    pub param_refs: Vec<Reference>,
    pub param_scope: ParamScope,
    /// The FMGs that the value is a text of.
    pub fmg_refs: Vec<Reference>,
    /// The names of the values, either one of the param enums or [`own_enum`](Self::own_enum).
    pub enum_name: Option<String>,
    /// The enum of that name in the same file.
    pub own_enum: Option<Arc<FieldEnum>>,
    /// A number that is only 0 or 1.
    pub is_bool: bool,
    pub is_padding: bool,
    pub is_unknown: bool,
    pub is_obsolete: bool,
    /// Without effect for this type, so it isn't shown.
    pub is_hidden: bool,
    /// The items are shown with their number behind the name.
    pub is_array: bool,
    /// The field is written by the file itself, and isn't shown.
    pub is_index: bool,
    pub is_position: bool,
    pub is_rotation: bool,
    pub is_scale: bool,
    pub is_entity_id: bool,
    /// The value is in the alias list of particles, sounds, event flags or talk scripts.
    pub particle_alias: bool,
    pub sound_alias: bool,
    pub flag_alias: bool,
    pub talk_alias: bool,
    /// The kind of ESD the value leads to: `Talk` or `MapGimmickParam`.
    pub esd_ref: Option<String>,
    /// The value has a name in [`MapData::spawn_states_of`](super::MapData::spawn_states_of) the row.
    pub has_spawn_states: bool,
    /// The value is the name of a model.
    pub is_model: bool,
}

/// `NpcParam`, `ItemLotParam+100` or `Bullet(kind=1)`: a param or an FMG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub name: String,
    /// Added to the value.
    pub offset: i32,
    /// The reference only counts when this other field has this value.
    pub condition: Option<(String, i32)>,
}

/// Which params the names of [`FieldMeta::param_refs`] stand for (`SpecialHandling`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ParamScope {
    #[default]
    Game,
    /// The banks for the area of the map, up to Dark Souls: `m10_LightBank`.
    Area,
    /// The param of the map in Dark Souls II: `generatorregistparam_m10_02_00_00`.
    Map,
    /// The params with the objects of the map in Dark Souls II, whatever the names are.
    MapObjects,
}

/// Names for the values of a field (`MapParamEnum`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldEnum {
    pub name: String,
    /// By the value as text.
    pub options: IndexMap<String, String>,
}

impl TypeMeta {
    /// Also gives what is wrong with single elements, which are left out.
    pub fn from_xml(data: &[u8]) -> Result<(Self, Vec<AppError>)> {
        let text = json::decode(data);
        // Each element that holds others adds a > without a / before it
        if text.split('>').filter(|before| !before.ends_with('/')).count() > MAX_OPEN_TAGS {
            return Err(AppError::invalid("There are too many elements inside of others"));
        }
        let xml = Document::parse(&text).map_err(|error| AppError::invalid(format!("It isn't valid XML: {error}")))?;
        let root = xml.root_element();
        if root.tag_name().name() != "MSBMETA" {
            return Err(AppError::invalid("There is no element MSBMETA"));
        }
        let version = root.attribute("XmlVersion").ok_or_else(|| AppError::invalid("There is no XmlVersion"))?;
        if parse_integer(version)? != XML_VERSION {
            let message = format!("The file has the version {version}, and only {XML_VERSION} can be read");
            return Err(AppError::invalid(message));
        }

        let mut meta = Self::default();
        let mut problems = Vec::new();
        if let Some(node) = child(root, "Self") {
            meta.wiki = wiki(node);
        }
        let mut enums = HashMap::new();
        for node in elements(root, "Enums") {
            let read = Arc::new(FieldEnum::read(node));
            if enums.contains_key(&read.name) {
                problems.push(twice(&read.name));
            } else {
                enums.insert(read.name.clone(), read);
            }
        }
        for node in elements(root, "Field") {
            let name = node.tag_name().name();
            match FieldMeta::read(node, &enums) {
                _ if meta.fields.contains_key(name) => problems.push(twice(name)),
                Ok(field) => {
                    meta.fields.insert(name.to_owned(), field);
                }
                Err(error) => problems.push(AppError { message: format!("{name}: {}", error.message), ..error }),
            }
        }
        Ok((meta, problems))
    }
}

fn twice(name: &str) -> AppError {
    AppError::invalid(format!("{name} is there twice. The first one is used"))
}

impl FieldMeta {
    fn read(node: Node, enums: &HashMap<String, Arc<FieldEnum>>) -> Result<Self> {
        let text = |name| attribute(node, name);
        let has = |name| node.has_attribute(name);
        let references = |name| {
            let list = text(name).unwrap_or_default();
            // C# fails when a param has no name
            list.split(',').filter(|text| !text.is_empty()).map(Reference::parse).collect::<Result<_>>()
        };
        let enum_name = text("Enum");
        let talk = || has("TalkAlias").then(|| "Talk".to_owned());
        Ok(Self {
            // C# shows an empty name for it
            alt_name: text("AltName").filter(|name| !name.is_empty()),
            wiki: wiki(node),
            param_refs: references("ParamRef")?,
            param_scope: match text("SpecialHandling").as_deref() {
                Some("BankParam") => ParamScope::Area,
                Some("MapParam") => ParamScope::Map,
                Some("ObjectInstanceParam") => ParamScope::MapObjects,
                _ => ParamScope::Game,
            },
            fmg_refs: references("FmgRef")?,
            own_enum: enum_name.as_ref().and_then(|name| enums.get(name)).cloned(),
            enum_name,
            is_bool: has("IsBool"),
            is_padding: has("Padding"),
            is_unknown: has("Unknown"),
            is_obsolete: has("Obsolete"),
            is_hidden: has("Hidden"),
            is_array: has("ArrayProperty"),
            is_index: has("IndexProperty"),
            is_position: has("PositionProperty"),
            is_rotation: has("RotationProperty"),
            is_scale: has("ScaleProperty"),
            is_entity_id: has("EntityIdentifier"),
            particle_alias: has("ParticleAlias"),
            sound_alias: has("SoundAlias"),
            flag_alias: has("FlagAlias"),
            talk_alias: has("TalkAlias"),
            esd_ref: text("EsdRef").or_else(talk).filter(|kind| !kind.is_empty()),
            has_spawn_states: has("SpawnStates"),
            is_model: has("ModelNameLink"),
        })
    }

    /// The full names of the params that the field of an object in `map` refers to.
    pub fn params(&self, map: &str) -> Vec<String> {
        let names = self.param_refs.iter().map(|reference| reference.name.as_str());
        match self.param_scope {
            _ if self.param_refs.is_empty() => Vec::new(),
            ParamScope::Game => names.map(str::to_owned).collect(),
            ParamScope::Area => {
                // The second map of m15 has banks of its own
                let area = if map == "m15_01_00_00" { "m51_1" } else { map.get(..3).unwrap_or(map) };
                names.map(|name| format!("{area}_{name}")).collect()
            }
            ParamScope::Map => names.map(|name| format!("{name}_{map}")).collect(),
            ParamScope::MapObjects => {
                let map = map.to_ascii_lowercase();
                ["mapobjectinstanceparam", "treasureboxparam"].map(|name| format!("{name}_{map}")).to_vec()
            }
        }
    }
}

impl Reference {
    /// `name+offset(field=value)`
    fn parse(text: &str) -> Result<Self> {
        let (target, condition) = match text.split_once('(') {
            Some((target, condition)) => (target.trim(), condition.trim().strip_suffix(')')),
            None => (text.trim(), None),
        };
        let (name, offset) = match target.split_once('+') {
            Some((name, offset)) => (name, parse_integer(offset)?),
            None => (target, 0),
        };
        let condition = condition.map(|condition| {
            let no_value = || AppError::invalid(format!("The condition \"{condition}\" has no value"));
            let (field, value) = condition.split_once('=').ok_or_else(no_value)?;
            Ok::<_, AppError>((field.trim().to_owned(), parse_integer(value.trim())?))
        });
        Ok(Self { name: name.to_owned(), offset, condition: condition.transpose()? })
    }
}

impl FieldEnum {
    fn read(node: Node) -> Self {
        let mut options = IndexMap::new();
        for option in node.children().filter(|node| is_named(node, "Option")) {
            if let (Some(value), Some(name)) = (attribute(option, "Value"), attribute(option, "Name")) {
                options.insert(value, name);
            }
        }
        Self { name: attribute(node, "Name").unwrap_or_default(), options }
    }
}

fn is_named(node: &Node, name: &str) -> bool {
    node.is_element() && node.tag_name().name() == name
}

fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|node| is_named(node, name))
}

/// The elements in the first child of that name.
fn elements<'a, 'i>(node: Node<'a, 'i>, name: &str) -> impl Iterator<Item = Node<'a, 'i>> {
    child(node, name).into_iter().flat_map(|node| node.children()).filter(Node::is_element)
}

fn wiki(node: Node) -> String {
    attribute(node, "Wiki").unwrap_or_default().replace("\\n", "\n")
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
    let quoted = escaped.find(['"', '\'']).and_then(|quote| escaped.get(quote..))?;
    let element = format!("<a v={quoted}/>");
    let kept = Document::parse(&element).ok().and_then(|xml| Some(xml.root_element().attribute("v")?.to_owned()));
    Some(kept.unwrap_or_else(|| attribute.value().to_owned()))
}

/// `int.Parse`
fn parse_integer(text: &str) -> Result<i32> {
    let is_blank = |c| matches!(c, ' ' | '\t'..='\r');
    text.trim_matches(is_blank).parse().map_err(|_| AppError::invalid(format!("\"{text}\" isn't a whole number")))
}
