//! What the parameters of each event type are: the XML files in Assets/TAE/<GAME>/Defs, which can also be DS Anim
//! Studio's.

use super::TaeFormat;
use crate::util::count;
use indexmap::IndexMap;
use roxmltree::Node;
use sb_io::{Error, Reader, Result, Vector2, Writer};
use serde::{Deserialize, Serialize};
use std::fmt::{Display, Formatter};

/// The event types of a game, in banks by ID.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Template {
    pub game: TaeFormat,
    pub banks: IndexMap<i64, BankTemplate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BankTemplate {
    pub id: i64,
    pub name: String,
    /// By event type.
    pub events: IndexMap<i32, EventTemplate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventTemplate {
    pub id: i32,
    pub name: String,
    /// By key, in the order they are stored.
    pub parameters: IndexMap<String, ParameterTemplate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParameterTemplate {
    pub param_type: ParamType,
    pub name: String,
    /// The name of the group this parameter is in, if any.
    pub name_group: Option<String>,
    /// The value the parameter always has. It isn't among the values of an event.
    pub value_to_assert: Option<ParamValue>,
    /// The value for a new event, when it isn't zero.
    pub default_value: Option<ParamValue>,
    /// The number of bytes of an `Aob`.
    pub aob_length: usize,
    /// Names of values, in display order.
    pub enum_entries: Option<IndexMap<String, ParamValue>>,
    /// The key of the enum the entries come from, when the template names one rather than listing them.
    pub enum_key: Option<String>,
}

/// The value type of a parameter. The X types are shown as hex.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParamType {
    /// Single-byte boolean.
    B,
    U8,
    X8,
    S8,
    U16,
    X16,
    S16,
    U32,
    X32,
    S32,
    U64,
    X64,
    S64,
    F32,
    /// Two floats to blend between from the start of the event to its end.
    F32Grad,
    F64,
    /// Array of bytes.
    Aob,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParamValue {
    B(bool),
    U8(u8),
    S8(i8),
    U16(u16),
    S16(i16),
    U32(u32),
    S32(i32),
    U64(u64),
    S64(i64),
    F32(f32),
    F32Grad(Vector2),
    F64(f64),
    Aob(Vec<u8>),
}

/// The values of an event's parameters by the keys of their templates, without those that always have the same value.
pub type Parameters = IndexMap<String, ParamValue>;

/// Looks up the options of an enum that a parameter names with its 'enum' attribute, as pairs of a name and the text of
/// a value in display order, or None when there is no enum by that key.
pub type EnumResolver<'a> = dyn Fn(&str) -> Option<Vec<(String, String)>> + 'a;

impl Template {
    pub fn from_xml(xml: &str) -> Result<Self> {
        Self::from_xml_with_enums(xml, &|_| None)
    }

    /// Reads a template whose parameters name their enums, rather than listing the entries.
    pub fn from_xml_with_enums(xml: &str, enums: &EnumResolver) -> Result<Self> {
        let document = roxmltree::Document::parse(xml.trim_start_matches('\u{FEFF}'))
            .map_err(|e| Error::invalid_data(format!("Invalid TAE template: {e}")))?;
        // DS Anim Studio templates call events actions, and list them without any banks
        let root = document.root_element();
        if !matches!(root.tag_name().name(), "event_template" | "action_template") {
            return Err(Error::invalid_data(format!("Not a TAE template: {}", root.tag_name().name())));
        }
        let game = root.attribute("game").unwrap_or_default();
        let game = TaeFormat::from_name(game)
            .ok_or_else(|| Error::invalid_data(format!("TAE template is for an unknown game '{game}'.")))?;

        let mut bank_nodes: Vec<Node> = root.children().filter(|n| n.has_tag_name("bank")).collect();
        if bank_nodes.is_empty() {
            bank_nodes.push(root);
        }
        let mut template = Self { game, banks: IndexMap::new() };
        let mut based_on = Vec::new();
        for node in bank_nodes {
            let bank = BankTemplate::from_xml(node, enums)?;
            based_on.push((bank.id, parse_attribute(node, "basedon", -1)?));
            let id = bank.id;
            if template.banks.insert(id, bank).is_some() {
                return Err(Error::invalid_data(format!("TAE Template has more than one bank with ID {id}.")));
            }
        }

        // A bank also has the events of the one it is based on, except for those it has its own version of
        for (id, source) in based_on.into_iter().filter(|&(_, source)| source != -1) {
            let source = template.banks.get(&source).ok_or_else(|| {
                Error::invalid_data(format!("TAE template bank {id} is based on bank {source}, which doesn't exist."))
            })?;
            let events = source.events.clone();
            let bank = &mut template.banks[&id];
            for (event_type, event) in events {
                bank.events.entry(event_type).or_insert(event);
            }
        }
        Ok(template)
    }

    pub fn event(&self, bank: i64, event_type: i32) -> Option<&EventTemplate> {
        self.banks.get(&bank)?.events.get(&event_type)
    }

    /// The template of an event type in the first bank that has it.
    pub fn event_in_any_bank(&self, event_type: i32) -> Option<&EventTemplate> {
        self.banks.values().find_map(|bank| bank.events.get(&event_type))
    }
}

impl BankTemplate {
    fn from_xml(node: Node, enums: &EnumResolver) -> Result<Self> {
        let id = parse_attribute(node, "id", 0)?;
        let name = node.attribute("name").unwrap_or_default().to_owned();
        let mut events = IndexMap::new();
        for node in node.children().filter(|n| n.has_tag_name("event") || n.has_tag_name("action")) {
            let event = EventTemplate::from_xml(node, enums).map_err(|e| {
                Error::invalid_data(format!("Event template in bank template {id} failed to read: {e}"))
            })?;
            let event_type = event.id;
            if events.insert(event_type, event).is_some() {
                return Err(Error::invalid_data(format!(
                    "TAE bank template {id} has more than one event with ID {event_type}."
                )));
            }
        }
        Ok(Self { id, name, events })
    }
}

impl EventTemplate {
    fn from_xml(node: Node, enums: &EnumResolver) -> Result<Self> {
        let id = node.attribute("id").ok_or_else(|| Error::invalid_data("TAE event template has no ID."))?;
        let id: i32 = parse(id)?;
        let name = node.attribute("name").map_or_else(|| format!("Event{id}"), str::to_owned);

        let mut parameters = IndexMap::new();
        let mut offset = 0;
        for node in node.children().filter(|n| !n.is_comment() && !is_blank_text(n)) {
            let mut parameter = ParameterTemplate::from_xml(node, offset, enums)
                .map_err(|e| Error::invalid_data(format!("Event {id} ({name}), parameter at 0x{offset:02X}: {e}")))?;
            let size = parameter.byte_count();

            // Unnamed parameters are told apart by their offset, and some templates repeat a name
            if parameters.contains_key(&parameter.key()) {
                parameter.name = format!("{} ({offset:02X})", parameter.name);
            }
            if let Some(repeated) = parameters.insert(parameter.key(), parameter) {
                return Err(Error::invalid_data(format!("Event {id} has two parameters '{}'", repeated.key())));
            }
            offset += size;
        }
        Ok(Self { id, name, parameters })
    }

    /// The byte count of the entire list of parameters.
    pub fn byte_count(&self) -> usize {
        self.parameters.values().map(ParameterTemplate::byte_count).sum()
    }

    /// The bytes of a new event.
    pub fn default_bytes(&self, big_endian: bool) -> Result<Vec<u8>> {
        let mut bw = Writer::new(big_endian);
        for p in self.parameters.values() {
            match p.value_to_assert.as_ref().or(p.default_value.as_ref()) {
                Some(value) => p.write_value(&mut bw, value)?,
                None => bw.write_pattern(p.byte_count(), 0),
            }
        }
        bw.finish()
    }

    /// The values in an event's parameter bytes. Bytes past the last parameter are ignored, and missing ones are zero.
    /// Values that should always be the same aren't checked: `fits` does.
    pub fn read_parameters(&self, bytes: &[u8], big_endian: bool) -> Result<Parameters> {
        let mut bytes = bytes.to_vec();
        bytes.resize(self.byte_count(), 0);
        let mut br = Reader::new(big_endian, &bytes);
        let mut values = Parameters::new();
        for (key, p) in &self.parameters {
            if p.value_to_assert.is_some() {
                br.skip(p.byte_count() as i64);
                continue;
            }
            let value = p.read_value(&mut br).map_err(|e| {
                Error::invalid_data(format!("Failed to read '{key}' of event type {} ({}): {e}", self.id, self.name))
            })?;
            values.insert(key.clone(), value);
        }
        Ok(values)
    }

    /// The parameter bytes for these values.
    pub fn write_parameters(&self, values: &Parameters, big_endian: bool) -> Result<Vec<u8>> {
        let mut bw = Writer::new(big_endian);
        for (key, p) in &self.parameters {
            let value = p.value_to_assert.as_ref().or_else(|| values.get(key)).ok_or_else(|| {
                Error::invalid_operation(format!("No value for '{key}' of event type {} ({})", self.id, self.name))
            })?;
            p.write_value(&mut bw, value)?;
        }
        bw.finish()
    }

    /// Whether the template writes the bytes back as they are. Templates aren't complete, and what one has wrong or
    /// doesn't know of would be lost by editing an event with it. The lengths can differ by the padding that goes
    /// unused, which is always zero.
    pub fn fits(&self, bytes: &[u8], big_endian: bool) -> bool {
        let Ok(mut written) =
            self.read_parameters(bytes, big_endian).and_then(|v| self.write_parameters(&v, big_endian))
        else {
            return false;
        };
        let mut original = bytes.to_vec();
        let length = original.len().max(written.len());
        original.resize(length, 0);
        written.resize(length, 0);
        original == written
    }
}

impl ParameterTemplate {
    fn from_xml(node: Node, offset: usize, enums: &EnumResolver) -> Result<Self> {
        let type_name = node.tag_name().name();
        let param_type = ParamType::from_name(type_name)
            .ok_or_else(|| Error::invalid_data(format!("Unknown parameter type '{type_name}'")))?;
        let mut p = Self {
            param_type,
            name: node.attribute("name").map_or_else(|| format!("Unk{offset:02X}"), str::to_owned),
            name_group: node.attribute("group").map(str::to_owned),
            value_to_assert: None,
            default_value: None,
            aob_length: 0,
            enum_entries: None,
            enum_key: node.attribute("enum").map(str::to_owned),
        };

        // The entries come first, for the default to be the name of one
        let mut options = p.enum_key.as_deref().and_then(enums);
        if options.is_none() {
            let entries: Vec<Node> = node.children().filter(|n| n.has_tag_name("entry")).collect();
            let attribute = |n: Node, name: &str| {
                let missing = || Error::invalid_data(format!("Enum entry has no {name}"));
                n.attribute(name).map(str::to_owned).ok_or_else(missing)
            };
            if !entries.is_empty() {
                let entries = entries.into_iter().map(|n| Ok((attribute(n, "name")?, attribute(n, "value")?)));
                options = Some(entries.collect::<Result<_>>()?);
            }
        }
        if let Some(options) = options {
            p.enum_entries = Some(IndexMap::new());
            for (name, value) in options {
                let value = p.parse_value(&value)?;
                let entries = p.enum_entries.get_or_insert_default();
                if entries.insert(name.clone(), value).is_some() {
                    return Err(Error::invalid_data(format!("Enum has more than one entry '{name}'")));
                }
            }
        }

        let value = |name: &str| {
            let child = node.children().find(|n| n.has_tag_name(name)).map(inner_text);
            child.or_else(|| node.attribute(name).map(str::to_owned)).map(|text| p.parse_value(&text)).transpose()
        };
        let (value_to_assert, default_value) = (value("assert")?, value("default")?);
        (p.value_to_assert, p.default_value) = (value_to_assert, default_value);

        match node.attribute("length") {
            Some(length) => p.aob_length = count(parse::<i32>(length)?)?,
            None if param_type == ParamType::Aob => {
                return Err(Error::invalid_data("An array of bytes but no length was specified"));
            }
            None => {}
        }
        if let Some(ParamValue::Aob(bytes)) = &p.value_to_assert {
            if bytes.len() != p.aob_length {
                return Err(Error::invalid_data(format!(
                    "AoB assert value length was {} but 'length' attribute was set to {}.",
                    bytes.len(),
                    p.aob_length
                )));
            }
        }
        Ok(p)
    }

    /// What the parameter is found by: its name, after the group it is in.
    pub fn key(&self) -> String {
        match &self.name_group {
            Some(group) => format!("{group}::{}", self.name),
            None => self.name.clone(),
        }
    }

    pub fn byte_count(&self) -> usize {
        match self.param_type {
            ParamType::B | ParamType::U8 | ParamType::X8 | ParamType::S8 => 1,
            ParamType::U16 | ParamType::X16 | ParamType::S16 => 2,
            ParamType::U32 | ParamType::X32 | ParamType::S32 | ParamType::F32 => 4,
            ParamType::U64 | ParamType::X64 | ParamType::S64 | ParamType::F32Grad | ParamType::F64 => 8,
            ParamType::Aob => self.aob_length,
        }
    }

    /// Converts text to a value: the name of an enum entry, or a number in the parameter's notation.
    pub fn parse_value(&self, text: &str) -> Result<ParamValue> {
        // An entry's value goes through its decimal form, also for the hex types, as in SoulsFormats
        let entry = self.enum_entries.as_ref().and_then(|e| e.get(text)).map(ToString::to_string);
        let text = entry.as_deref().unwrap_or(text);

        Ok(match self.param_type {
            ParamType::B => match text.trim().to_lowercase().as_str() {
                "true" | "1" => ParamValue::B(true),
                "false" | "0" => ParamValue::B(false),
                _ => {
                    return Err(Error::invalid_data(
                        "Boolean value must be either 'True' or 'False', case-insensitive.",
                    ))
                }
            },
            ParamType::U8 => ParamValue::U8(parse(text)?),
            ParamType::X8 => ParamValue::U8(parse_hex(text)?),
            ParamType::S8 => ParamValue::S8(parse(text)?),
            ParamType::U16 => ParamValue::U16(parse(text)?),
            ParamType::X16 => ParamValue::U16(parse_hex(text)?),
            ParamType::S16 => ParamValue::S16(parse(text)?),
            ParamType::U32 => ParamValue::U32(parse(text)?),
            ParamType::X32 => ParamValue::U32(parse_hex(text)?),
            ParamType::S32 => ParamValue::S32(parse(text)?),
            ParamType::U64 => ParamValue::U64(parse(text)?),
            ParamType::X64 => ParamValue::U64(parse_hex(text)?),
            ParamType::S64 => ParamValue::S64(parse(text)?),
            ParamType::F32 => ParamValue::F32(parse(text)?),
            ParamType::F32Grad => {
                let mut parts = text.split('|');
                let mut part = || parse(parts.next().unwrap_or_default());
                ParamValue::F32Grad(Vector2::new(part()?, part()?))
            }
            ParamType::F64 => ParamValue::F64(parse(text)?),
            ParamType::Aob => ParamValue::Aob(
                text.split(['\n', ' ']).filter(|b| !b.trim().is_empty()).map(parse_hex).collect::<Result<_>>()?,
            ),
        })
    }

    /// Converts a value to text: the name of an enum entry if it has one, or a number in the parameter's notation.
    pub fn format_value(&self, value: &ParamValue) -> String {
        if !matches!(value, ParamValue::Aob(_)) {
            if let Some((name, _)) = self.enum_entries.iter().flatten().find(|(_, v)| *v == value) {
                return name.clone();
            }
        }
        match (self.param_type, value) {
            (ParamType::X8, ParamValue::U8(v)) => format!("{v:02X}"),
            (ParamType::X16, ParamValue::U16(v)) => format!("{v:04X}"),
            (ParamType::X32, ParamValue::U32(v)) => format!("{v:08X}"),
            (ParamType::X64, ParamValue::U64(v)) => format!("{v:016X}"),
            _ => value.to_string(),
        }
    }

    fn read_value(&self, br: &mut Reader) -> Result<ParamValue> {
        Ok(match self.param_type {
            ParamType::B => ParamValue::B(br.read_bool()?),
            ParamType::U8 | ParamType::X8 => ParamValue::U8(br.read_u8()?),
            ParamType::S8 => ParamValue::S8(br.read_i8()?),
            ParamType::U16 | ParamType::X16 => ParamValue::U16(br.read_u16()?),
            ParamType::S16 => ParamValue::S16(br.read_i16()?),
            ParamType::U32 | ParamType::X32 => ParamValue::U32(br.read_u32()?),
            ParamType::S32 => ParamValue::S32(br.read_i32()?),
            ParamType::U64 | ParamType::X64 => ParamValue::U64(br.read_u64()?),
            ParamType::S64 => ParamValue::S64(br.read_i64()?),
            ParamType::F32 => ParamValue::F32(br.read_f32()?),
            ParamType::F32Grad => ParamValue::F32Grad(br.read_vector2()?),
            ParamType::F64 => ParamValue::F64(br.read_f64()?),
            ParamType::Aob => ParamValue::Aob(br.read_bytes(self.aob_length)?.to_vec()),
        })
    }

    /// Fails for a value of another type, which would move the parameters after it.
    fn write_value(&self, bw: &mut Writer, value: &ParamValue) -> Result<()> {
        match (self.param_type, value) {
            (ParamType::B, ParamValue::B(v)) => bw.write_bool(*v),
            (ParamType::U8 | ParamType::X8, ParamValue::U8(v)) => bw.write_u8(*v),
            (ParamType::S8, ParamValue::S8(v)) => bw.write_i8(*v),
            (ParamType::U16 | ParamType::X16, ParamValue::U16(v)) => bw.write_u16(*v),
            (ParamType::S16, ParamValue::S16(v)) => bw.write_i16(*v),
            (ParamType::U32 | ParamType::X32, ParamValue::U32(v)) => bw.write_u32(*v),
            (ParamType::S32, ParamValue::S32(v)) => bw.write_i32(*v),
            (ParamType::U64 | ParamType::X64, ParamValue::U64(v)) => bw.write_u64(*v),
            (ParamType::S64, ParamValue::S64(v)) => bw.write_i64(*v),
            (ParamType::F32, ParamValue::F32(v)) => bw.write_f32(*v),
            (ParamType::F32Grad, ParamValue::F32Grad(v)) => bw.write_vector2(*v),
            (ParamType::F64, ParamValue::F64(v)) => bw.write_f64(*v),
            (ParamType::Aob, ParamValue::Aob(v)) if v.len() == self.aob_length => bw.write_bytes(v),
            _ => {
                return Err(Error::invalid_operation(format!(
                    "'{}' takes a {:?} of {} bytes, not {value:?}.",
                    self.key(),
                    self.param_type,
                    self.byte_count()
                )))
            }
        }
        Ok(())
    }
}

impl ParamType {
    /// The type as templates name it.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "b" => Self::B,
            "u8" => Self::U8,
            "x8" => Self::X8,
            "s8" => Self::S8,
            "u16" => Self::U16,
            "x16" => Self::X16,
            "s16" => Self::S16,
            "u32" => Self::U32,
            "x32" => Self::X32,
            "s32" => Self::S32,
            "u64" => Self::U64,
            "x64" => Self::X64,
            "s64" => Self::S64,
            "f32" => Self::F32,
            "f32grad" => Self::F32Grad,
            "f64" => Self::F64,
            "aob" => Self::Aob,
            _ => return None,
        })
    }
}

/// The value as text, without the names and hex notation of a parameter.
impl Display for ParamValue {
    fn fmt(&self, f: &mut Formatter) -> std::fmt::Result {
        f.write_str(&match self {
            Self::B(true) => "True".to_owned(),
            Self::B(false) => "False".to_owned(),
            Self::U8(v) => v.to_string(),
            Self::S8(v) => v.to_string(),
            Self::U16(v) => v.to_string(),
            Self::S16(v) => v.to_string(),
            Self::U32(v) => v.to_string(),
            Self::S32(v) => v.to_string(),
            Self::U64(v) => v.to_string(),
            Self::S64(v) => v.to_string(),
            Self::F32(v) => {
                let shortest = format!("{v:e}");
                let even = format!("{v:.*e}", digits_after_point(&shortest));
                format_float(if even.parse() == Ok(*v) { &even } else { &shortest }, 9)
            }
            Self::F32Grad(v) => format!("{}|{}", Self::F32(v.x), Self::F32(v.y)),
            Self::F64(v) => {
                let shortest = format!("{v:e}");
                let even = format!("{v:.*e}", digits_after_point(&shortest));
                format_float(if even.parse() == Ok(*v) { &even } else { &shortest }, 17)
            }
            Self::Aob(v) => v.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "),
        })
    }
}

/// Lays out the shortest digits of a float as .NET does, which switches to an exponent for a number that would need more
/// than the type's precision in digits before the point, or four zeroes after it. Takes Rust's exponent notation.
fn format_float(shortest: &str, precision: i32) -> String {
    let Some((mantissa, exponent)) = shortest.split_once('e') else {
        return match shortest {
            "inf" => "Infinity".to_owned(),
            "-inf" => "-Infinity".to_owned(),
            other => other.to_owned(),
        };
    };
    let (sign, mantissa) = mantissa.strip_prefix('-').map_or(("", mantissa), |m| ("-", m));
    let exponent: i32 = exponent.parse().unwrap_or_default();
    let digits = mantissa.replace('.', "");

    if exponent >= precision || exponent < -4 {
        let sign_of_exponent = if exponent < 0 { '-' } else { '+' };
        return format!("{sign}{mantissa}E{sign_of_exponent}{:02}", exponent.abs());
    }
    if exponent < 0 {
        return format!("{sign}0.{}{digits}", "0".repeat(-exponent as usize - 1));
    }
    let whole = exponent as usize + 1;
    if digits.len() <= whole {
        format!("{sign}{digits:0<whole$}")
    } else {
        format!("{sign}{}.{}", &digits[..whole], &digits[whole..])
    }
}

/// The digits after the point of a float in exponent notation. Where the shortest text could end in either of two digits,
/// Rust rounds up while .NET takes the even one, as Rust does itself when it is told how many digits to write.
fn digits_after_point(text: &str) -> usize {
    text.split_once('e').and_then(|(mantissa, _)| mantissa.split_once('.')).map_or(0, |(_, digits)| digits.len())
}

/// Whitespace between elements.
fn is_blank_text(node: &Node) -> bool {
    node.is_text() && node.text().unwrap_or_default().trim().is_empty()
}

fn inner_text(node: Node) -> String {
    node.descendants().filter(Node::is_text).filter_map(|n| n.text()).collect()
}

fn parse_attribute(node: Node, name: &str, default: i64) -> Result<i64> {
    node.attribute(name).map_or(Ok(default), parse)
}

fn parse<T: std::str::FromStr<Err: Display>>(text: &str) -> Result<T> {
    text.trim().parse().map_err(|e| Error::invalid_data(format!("Invalid value '{text}': {e}")))
}

fn parse_hex<T: TryFrom<u64>>(text: &str) -> Result<T> {
    let digits = text.trim();
    // A sign is accepted by from_str_radix, but isn't hex
    let value = if digits.starts_with('+') { None } else { u64::from_str_radix(digits, 16).ok() };
    value
        .and_then(|v| T::try_from(v).ok())
        .ok_or_else(|| Error::invalid_data(format!("Invalid hexadecimal value '{text}'")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_format_as_in_dotnet() {
        let singles = [
            (0.0, "0"),
            (-0.0, "-0"),
            (1.5, "1.5"),
            (1e-4, "0.0001"),
            (1.2345e-5, "1.2345E-05"),
            (12345678.0, "12345678"),
            (93878168.0, "93878170"),
            (123450000.0, "123450000"),
            (1e9, "1E+09"),
            (-1.2345678e10, "-1.2345678E+10"),
            (f32::MAX, "3.4028235E+38"),
            (f32::NAN, "NaN"),
            (f32::NEG_INFINITY, "-Infinity"),
        ];
        for (value, text) in singles {
            assert_eq!(ParamValue::F32(value).to_string(), text);
        }
        let doubles = [
            (0.1, "0.1"),
            (12345678901234567.0, "12345678901234568"),
            (1e16, "10000000000000000"),
            (1e17, "1E+17"),
            (1.23456789012345e17, "1.23456789012345E+17"),
        ];
        for (value, text) in doubles {
            assert_eq!(ParamValue::F64(value).to_string(), text);
        }
    }

    #[test]
    fn values_of_another_type_are_not_written() {
        let xml = r#"<event_template game="SDT"><event id="1"><s32 name="A"/><aob name="B" length="4"/></event></event_template>"#;
        let template = Template::from_xml(xml).unwrap();
        let event = template.event(0, 1).unwrap();
        let mut values = event.read_parameters(&[1, 0, 0, 0, 2, 3], false).unwrap();
        assert_eq!(event.write_parameters(&values, false).unwrap(), [1, 0, 0, 0, 2, 3, 0, 0]);

        values["A"] = ParamValue::U8(1);
        assert!(event.write_parameters(&values, false).is_err());
        values.shift_remove("A");
        assert!(event.write_parameters(&values, false).is_err());
    }

    #[test]
    fn invalid_templates_fail() {
        let event = |parameters: &str| {
            Template::from_xml(&format!(
                r#"<event_template game="DS3"><event id="1">{parameters}</event></event_template>"#
            ))
        };
        assert!(event("<s32/>").is_ok());
        assert!(event("<s32 default=\"x\"/>").is_err());
        assert!(event("<u8 default=\"256\"/>").is_err());
        assert!(event("<x8 default=\"+1\"/>").is_err());
        assert!(event("<aob/>").is_err());
        assert!(event("<aob length=\"-1\"/>").is_err());
        assert!(event("<aob length=\"2\" assert=\"1\"/>").is_err());
        assert!(event("<other/>").is_err());
        assert!(Template::from_xml("<event_template game=\"XYZ\"/>").is_err());
        assert!(Template::from_xml("<other/>").is_err());
        assert!(Template::from_xml("").is_err());
        assert!(
            Template::from_xml("<event_template game=\"DS3\"><bank id=\"1\" basedon=\"2\"/></event_template>").is_err()
        );
    }
}
