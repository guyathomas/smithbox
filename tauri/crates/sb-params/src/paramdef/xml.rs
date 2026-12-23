use super::{DefType, EditFlags, Field, ParamDef};
use crate::dotnet::{self, NEW_LINE};
use crate::param_util::{self, is_array_type, is_bit_type};
use crate::Value;
use regex::Regex;
use roxmltree::{Document, Node, ParsingOptions};
use sb_io::{encoding, Error, Result};
use std::sync::LazyLock;

pub const CURRENT_XML_VERSION: i32 = 3;

/// How deep elements may be nested. Paramdefs need four levels.
const MAX_DEPTH: usize = 100;

// .NET's $ also matches before a line break at the end
static DEF_OUTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?<type>\S+)\s+(?<name>.+?)(?:\s*=\s*(?<default>\S+))?\n?$").expect("valid pattern")
});
static DEF_BIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?<name>.+?)\s*:\s*(?<size>\d+)\n?$").expect("valid pattern"));
static DEF_ARRAY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?<name>.+?)\s*\[\s*(?<length>\d+)\]\n?$").expect("valid pattern"));

/// What .NET's `\w` allows: it sees characters outside the basic plane as two surrogates, which aren't word characters.
static FIELD_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[[\p{L}\p{Mn}\p{Nd}\p{Pc}]&&[\u{0}-\u{FFFF}]]+\n?$").expect("valid pattern"));

fn missing(name: &str) -> Error {
    Error::invalid_data(format!("Missing element: {name}"))
}

fn child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children().find(|c| is_named(c, name))
}

fn is_named(node: &Node, name: &str) -> bool {
    node.is_element() && node.tag_name().name() == name && node.tag_name().namespace().is_none()
}

/// All text inside a node. .NET drops text that is only whitespace, unless the XML asks to keep it or it is written as
/// a character reference or CDATA.
fn inner_text(node: Node) -> String {
    node.descendants()
        .filter(Node::is_text)
        .filter(|text| {
            let value = text.text().unwrap_or("");
            !value.chars().all(|c| matches!(c, ' ' | '\t' | '\r' | '\n'))
                || text.document().input_text()[text.range()].contains(['&', '['])
                || preserves_space(*text)
        })
        .filter_map(|text| text.text())
        .collect()
}

fn preserves_space(node: Node) -> bool {
    node.ancestors().find_map(|n| n.attribute(("http://www.w3.org/XML/1998/namespace", "space"))) == Some("preserve")
}

fn child_text(node: Node, name: &str) -> Option<String> {
    child(node, name).map(inner_text)
}

fn parse_child<T>(node: Node, name: &str, parse: impl FnOnce(&str) -> Result<T>) -> Result<Option<T>> {
    child_text(node, name).map(|text| parse(&text)).transpose()
}

/// Decodes a file by its byte order mark, or as UTF-8 without one.
fn decode(data: &[u8]) -> Result<String> {
    match data {
        [0xFF, 0xFE, rest @ ..] => Ok(encoding::decode_utf16(rest, false)),
        [0xFE, 0xFF, rest @ ..] => Ok(encoding::decode_utf16(rest, true)),
        _ => {
            let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
            let text = std::str::from_utf8(data)
                .map_err(|e| Error::invalid_data(format!("The XML is not UTF-8: {e}")))?;
            Ok(text.to_string())
        }
    }
}

/// The text of an XML file, once it is certain that roxmltree can parse it without running out of stack.
pub fn xml_text(data: &[u8]) -> Result<String> {
    let text = decode(data)?;
    check_depth(&text)?;
    Ok(text)
}

/// Refuses XML that is nested so deep that the parser, which is recursive, would run out of stack.
fn check_depth(text: &str) -> Result<()> {
    // With a DTD, what looks like a comment or an attribute can be an entity's value that hides the elements after it
    let has_dtd = text.contains("<!DOCTYPE");
    let after = |text: &'_ str, end: &str| text.find(end).map_or(text.len(), |i| i + end.len());
    let mut depth = 0usize;
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        rest = &rest[start..];
        let length = if !has_dtd && rest.starts_with("<!--") {
            4 + after(&rest[4..], "-->")
        } else if !has_dtd && rest.starts_with("<![CDATA[") {
            after(rest, "]]>")
        } else if !has_dtd && rest.starts_with("<?") {
            after(rest, "?>")
        } else if rest.starts_with("<!") || rest.starts_with("<?") {
            2
        } else if rest.starts_with("</") {
            depth = depth.saturating_sub(1);
            2
        } else {
            // A > in an attribute's value doesn't end the tag
            let mut quote = None;
            let end = rest.bytes().position(|b| {
                match quote {
                    Some(open) if b == open => quote = None,
                    None if matches!(b, b'"' | b'\'') => quote = Some(b),
                    _ => {}
                }
                b == b'>' && (quote.is_none() || has_dtd)
            });
            // The parser doesn't get past a tag without an end either
            let Some(end) = end else { break };
            if quote.is_some() || !rest[..end].ends_with('/') {
                depth += 1;
            }
            end
        };
        if depth > MAX_DEPTH {
            return Err(Error::invalid_data("The XML elements are nested too deep."));
        }
        rest = &rest[length..];
    }
    Ok(())
}

impl ParamDef {
    /// Reads an XML paramdef file.
    ///
    /// If `version_aware` is set, the fields keep the regulation versions they exist in, so the def can be used on
    /// older regulations. Otherwise only the fields of the latest version are read.
    ///
    /// Line breaks in descriptions become \n, as the XML standard says.
    pub fn from_xml(data: &[u8], version_aware: bool) -> Result<Self> {
        let text = xml_text(data)?;
        let options = ParsingOptions { allow_dtd: true, ..ParsingOptions::default() };
        let xml = Document::parse_with_options(&text, options)
            .map_err(|e| Error::invalid_data(format!("The paramdef is not valid XML: {e}")))?;
        let root = xml.root_element();
        if !is_named(&root, "PARAMDEF") {
            return Err(missing("PARAMDEF"));
        }

        // In the interest of maximum compatibility, the XML version isn't checked; just try everything and hope it
        // works.
        let read_i16 = |name: &str, old_name: &str| -> Result<i16> {
            match parse_child(root, name, dotnet::parse_integer)? {
                Some(value) => Ok(value),
                None => parse_child(root, old_name, dotnet::parse_integer)?.ok_or_else(|| missing(old_name)),
            }
        };
        let read_bool = |name: &str| parse_child(root, name, dotnet::parse_bool)?.ok_or_else(|| missing(name));

        let mut def = Self {
            param_type: child_text(root, "ParamType").ok_or_else(|| missing("ParamType"))?,
            data_version: read_i16("DataVersion", "Unk06")?,
            big_endian: read_bool("BigEndian")?,
            unicode: read_bool("Unicode")?,
            format_version: read_i16("FormatVersion", "Version")?,
            fields: Vec::new(),
            version_aware: false,
        };
        for fields in root.children().filter(|n| is_named(n, "Fields")) {
            for node in fields.children().filter(|n| is_named(n, "Field")) {
                if let Some(field) = read_field(&def, node, version_aware)? {
                    def.fields.push(field);
                }
            }
        }
        def.version_aware = version_aware;
        Ok(def)
    }

    /// Writes an XML paramdef file. `include_offsets` adds a comment with the row offset where it changes.
    pub fn to_xml(&self, xml_version: i32, include_offsets: bool) -> Result<Vec<u8>> {
        if !(0..=CURRENT_XML_VERSION).contains(&xml_version) {
            return Err(Error::invalid_operation(format!("XML version {xml_version} not recognized.")));
        }
        let old_names = xml_version == 0;

        let mut xw = XmlWriter { out: "\u{FEFF}<?xml version=\"1.0\" encoding=\"utf-8\"?>".into() };
        xw.line(0, &format!("<PARAMDEF XmlVersion=\"{xml_version}\">"));
        xw.element(1, "ParamType", &self.param_type)?;
        xw.element(1, if old_names { "Unk06" } else { "DataVersion" }, &self.data_version.to_string())?;
        xw.element(1, "BigEndian", dotnet::format_bool(self.big_endian))?;
        xw.element(1, "Unicode", dotnet::format_bool(self.unicode))?;
        xw.element(1, if old_names { "Version" } else { "FormatVersion" }, &self.format_version.to_string())?;

        if self.fields.is_empty() {
            xw.line(1, "<Fields />");
        } else {
            xw.line(1, "<Fields>");
            let mut offset = 0;
            for (i, field) in self.fields.iter().enumerate() {
                if include_offsets {
                    let current_size = self.fields_size(i + 1);
                    if current_size != offset {
                        xw.line(2, &format!("<!-- +0x{offset:X} -->"));
                        offset = current_size;
                    }
                }
                write_field(self, field, &mut xw)?;
            }
            xw.line(1, "</Fields>");
        }
        xw.line(0, "</PARAMDEF>");
        Ok(xw.out.into_bytes())
    }
}

fn read_field(def: &ParamDef, node: Node, version_aware: bool) -> Result<Option<Field>> {
    let read_version = |name: &str| -> Result<u64> {
        node.attribute(name).map_or(Ok(0), |text| {
            dotnet::parse_integer(text)
                .map_err(|_| Error::invalid_data(format!("{name} attribute is not a valid integer")))
        })
    };
    let first_version = read_version("FirstVersion")?;
    let removed_version = read_version("RemovedVersion")?;

    // Without version awareness the def is for the latest version, which has no field that was ever removed
    if !version_aware && removed_version != 0 {
        return Ok(None);
    }

    let field_def = node.attribute("Def").ok_or_else(|| missing("Def"))?;
    let outer = DEF_OUTER
        .captures(field_def)
        .ok_or_else(|| Error::invalid_data(format!("Field definition not recognized: {field_def}")))?;
    let display_type = DefType::parse(&outer["type"])?;
    let mut field = Field::new(def, display_type, "");
    if let Some(default) = outer.name("default") {
        field.default = parse_variable_value(def, display_type, default.as_str())?;
    }

    let mut internal_name = outer["name"].trim();
    let bit_match = DEF_BIT.captures(internal_name).filter(|_| is_bit_type(display_type));
    let array_match = DEF_ARRAY.captures(internal_name);
    if let Some(captures) = bit_match {
        field.bit_size = dotnet::parse_integer(&captures["size"])?;
        internal_name = captures.name("name").map_or("", |m| m.as_str());
    } else if is_array_type(display_type) {
        let captures =
            array_match.ok_or_else(|| Error::invalid_data(format!("Field has no array length: {field_def}")))?;
        field.array_length = dotnet::parse_integer(&captures["length"])?;
        internal_name = captures.name("name").map_or("", |m| m.as_str());
    }
    field.internal_name = internal_name.into();

    field.display_name = child_text(node, "DisplayName").unwrap_or_else(|| field.internal_name.clone());
    if let Some(internal_type) = child_text(node, "Enum") {
        field.internal_type = internal_type;
    }
    field.description = child_text(node, "Description");
    if let Some(display_format) = child_text(node, "DisplayFormat") {
        field.display_format = display_format;
    }
    if let Some(edit_flags) = parse_child(node, "EditFlags", EditFlags::parse)? {
        field.edit_flags = edit_flags;
    }
    for (name, value) in
        [("Minimum", &mut field.minimum), ("Maximum", &mut field.maximum), ("Increment", &mut field.increment)]
    {
        // Types without a value ignore whatever the element says
        if value.is_some() {
            if let Some(text) = child_text(node, name) {
                *value = parse_variable_value(def, display_type, &text)?;
            }
        }
    }
    field.sort_id = parse_child(node, "SortID", dotnet::parse_integer)?.unwrap_or(0);

    field.unk_b8 = child_text(node, "UnkB8");
    field.unk_c0 = child_text(node, "UnkC0");
    field.unk_c8 = child_text(node, "UnkC8");

    if version_aware {
        field.first_regulation_version = first_version;
        field.removed_regulation_version = removed_version;
    }

    if !FIELD_NAME.is_match(&field.internal_name) {
        return Err(Error::invalid_data(format!(
            "Disallowed field name found in paramdef: {}, name: {}",
            def.param_type, field.internal_name
        )));
    }
    // A name may repeat if the versions of the fields don't overlap, i.e. one replaces the other
    let overlaps = |other: &Field| {
        !version_aware
            || (field.removed_regulation_version == 0
                || field.removed_regulation_version > other.first_regulation_version)
                && (other.removed_regulation_version == 0
                    || field.first_regulation_version < other.removed_regulation_version)
    };
    if def.fields.iter().any(|other| other.internal_name == field.internal_name && overlaps(other)) {
        return Err(Error::invalid_data(format!(
            "Repeated field name found in paramdef: {}, name: {}",
            def.param_type, field.internal_name
        )));
    }
    Ok(Some(field))
}

fn parse_variable_value(def: &ParamDef, display_type: DefType, text: &str) -> Result<Option<Value>> {
    if !def.variable_editor_value_types() {
        return Ok(Some(Value::F32(dotnet::parse_f32(text)?)));
    }
    Ok(match display_type {
        DefType::F32 | DefType::Angle32 => Some(Value::F32(dotnet::parse_f32(text)?)),
        DefType::F64 => Some(Value::F64(dotnet::parse_f64(text)?)),
        DefType::Dummy8 | DefType::FixStr | DefType::FixStrW => None,
        _ => Some(Value::I32(dotnet::parse_integer(text)?)),
    })
}

/// A value as the type XML paramdefs of this version store it in, or None for types that have no value.
fn variable_value(def: &ParamDef, display_type: DefType, value: Option<&Value>) -> Result<Option<Value>> {
    let zero = Value::I32(0);
    let value = value.unwrap_or(&zero);
    if !def.variable_editor_value_types() {
        return Ok(Some(Value::F32(value.to_f32()?)));
    }
    Ok(match display_type {
        DefType::F32 | DefType::Angle32 => Some(Value::F32(value.to_f32()?)),
        DefType::F64 => Some(Value::F64(value.to_f64()?)),
        DefType::Dummy8 | DefType::FixStr | DefType::FixStrW => None,
        _ => Some(Value::I32(value.to_i32()?)),
    })
}

fn write_field(def: &ParamDef, field: &Field, xw: &mut XmlWriter) -> Result<()> {
    let display_type = field.display_type;
    let variable = def.variable_editor_value_types();

    let mut field_def = field.to_string();
    if field.default != param_util::default_default(variable, display_type) {
        let default = variable_value(def, display_type, field.default.as_ref())?;
        field_def += &format!(" = {}", default.map_or("null".into(), |v| v.to_string()));
    }

    let mut start = format!("<Field Def=\"{}\"", escape(&field_def, true)?);
    if def.version_aware && field.first_regulation_version != 0 {
        start += &format!(" FirstVersion=\"{}\"", field.first_regulation_version);
    }
    if def.version_aware && field.removed_regulation_version != 0 {
        start += &format!(" RemovedVersion=\"{}\"", field.removed_regulation_version);
    }

    let mut elements: Vec<(&str, String)> = Vec::new();
    // The binary versions before 102 have no internal names, which isn't the same as an empty one
    let unnamed = field.internal_name.is_empty() && def.format_version < 102;
    if field.display_name != field.internal_name || unnamed {
        elements.push(("DisplayName", field.display_name.clone()));
    }
    if field.internal_type != display_type.name() {
        elements.push(("Enum", field.internal_type.clone()));
    }
    elements.extend(field.description.clone().map(|text| ("Description", text)));
    if field.display_format != param_util::default_format(display_type) {
        elements.push(("DisplayFormat", field.display_format.clone()));
    }
    if field.edit_flags != param_util::default_edit_flags(display_type) {
        elements.push(("EditFlags", field.edit_flags.to_string()));
    }
    for (name, value, default) in [
        ("Minimum", &field.minimum, param_util::default_minimum(variable, display_type)),
        ("Maximum", &field.maximum, param_util::default_maximum(variable, display_type)),
        ("Increment", &field.increment, param_util::default_increment(variable, display_type)),
    ] {
        if let Some(value) = variable_value(def, display_type, value.as_ref())? {
            // Floats of the older versions are compared with !=, so NaN is always written
            let is_nan = !variable && matches!(value, Value::F32(v) if v.is_nan());
            if is_nan || Some(&value) != default.as_ref() {
                elements.push((name, value.to_string()));
            }
        }
    }
    if field.sort_id != 0 {
        elements.push(("SortID", field.sort_id.to_string()));
    }
    elements.extend(field.unk_b8.clone().map(|text| ("UnkB8", text)));
    elements.extend(field.unk_c0.clone().map(|text| ("UnkC0", text)));
    elements.extend(field.unk_c8.clone().map(|text| ("UnkC8", text)));

    if elements.is_empty() {
        xw.line(2, &(start + " />"));
        return Ok(());
    }
    xw.line(2, &(start + ">"));
    for (name, text) in elements {
        xw.element(3, name, &text)?;
    }
    xw.line(2, "</Field>");
    Ok(())
}

/// Writes elements on their own lines, as .NET's `XmlWriter` does with `Indent` set.
struct XmlWriter {
    out: String,
}

impl XmlWriter {
    fn line(&mut self, depth: usize, text: &str) {
        self.out.push_str(NEW_LINE);
        self.out.extend(std::iter::repeat_n("  ", depth));
        self.out.push_str(text);
    }

    fn element(&mut self, depth: usize, name: &str, text: &str) -> Result<()> {
        if text.is_empty() {
            self.line(depth, &format!("<{name} />"));
        } else {
            self.line(depth, &format!("<{name}>{}</{name}>", escape(text, false)?));
        }
        Ok(())
    }
}

fn escape(text: &str, attribute: bool) -> Result<String> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            '\t' if attribute => out.push_str("&#x9;"),
            '\n' if attribute => out.push_str("&#xA;"),
            '\r' if attribute => out.push_str("&#xD;"),
            // Every kind of line break is written as this system's
            '\r' => {
                chars.next_if_eq(&'\n');
                out.push_str(NEW_LINE);
            }
            '\n' => out.push_str(NEW_LINE),
            '\0'..='\u{8}' | '\u{B}' | '\u{C}' | '\u{E}'..='\u{1F}' | '\u{FFFE}' | '\u{FFFF}' => {
                return Err(Error::invalid_operation(format!(
                    "The character 0x{:X} can't be written as XML.",
                    u32::from(c)
                )));
            }
            _ => out.push(c),
        }
    }
    Ok(out)
}
