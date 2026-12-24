//! JSON as `System.Text.Json` writes it, and changes to a file that leave alone what this program doesn't know.

use std::borrow::Cow;
use std::io;

use indexmap::IndexMap;
use sb_contract::{AppError, Result};
use serde::de::DeserializeOwned;
use serde::{Serialize, Serializer};
use serde_json::ser::{CharEscape, CompactFormatter, Formatter, PrettyFormatter};
use serde_json::value::RawValue;

use super::escapes;

/// Which characters are escaped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoder {
    /// Everything but plain ASCII, and `"&'+<>` with the backtick. Settings, projects and most other files.
    Default,
    /// `JavaScriptEncoder.UnsafeRelaxedJsonEscaping`: aliases, enums and other files people read.
    Relaxed,
}

/// The line break of a file the C# program writes on this system.
pub const NEWLINE: &str = if cfg!(windows) { "\r\n" } else { "\n" };

/// What `JsonSerializer.Serialize` gives with `WriteIndented`. Infinite numbers and NaN become null (C# fails there).
pub fn to_string<T: Serialize + ?Sized>(value: &T, encoder: Encoder) -> Result<String> {
    let text = write(value, DotNet { layout: PrettyFormatter::new(), encoder })?;
    // Line breaks in a text are escaped, so all of these are between values
    Ok(if NEWLINE == "\n" { text } else { text.replace('\n', NEWLINE) })
}

/// The same without `WriteIndented`: all on one line.
pub fn to_line<T: Serialize + ?Sized>(value: &T, encoder: Encoder) -> Result<String> {
    write(value, DotNet { layout: CompactFormatter, encoder })
}

/// Reads what [`to_string`] or the C# program wrote. A BOM is skipped.
pub fn from_str<T: DeserializeOwned>(text: &str) -> Result<T> {
    Ok(serde_json::from_str(without_bom(text))?)
}

/// `File.ReadAllText`: UTF-8 unless the file begins with another BOM.
pub fn decode(bytes: &[u8]) -> Cow<'_, str> {
    let wide = |of: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..].as_chunks().0.iter().map(|unit| of(*unit)).collect();
        Cow::Owned(String::from_utf16_lossy(&units))
    };
    match bytes {
        [0xFF, 0xFE, ..] => wide(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => wide(u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, text @ ..] => String::from_utf8_lossy(text),
        _ => String::from_utf8_lossy(bytes),
    }
}

/// The text of a file (`text`) with what changed from `old` to `new` put in. Keys that only the file has stay, and so do
/// changes another program made to other keys.
pub fn update<T: Serialize>(text: &str, old: &T, new: &T, encoder: Encoder) -> Result<String> {
    let (old, new) = (to_object(old)?, to_object(new)?);
    to_string(&merge(&old, &new, &parse_object(text)?, Order::Declared, false), encoder)
}

fn without_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

fn write<T: Serialize + ?Sized>(value: &T, formatter: impl Formatter) -> Result<String> {
    let mut out = Vec::new();
    value.serialize(&mut serde_json::Serializer::with_formatter(&mut out, formatter))?;
    String::from_utf8(out).map_err(|error| AppError::internal(error.to_string()))
}

struct DotNet<L> {
    layout: L,
    encoder: Encoder,
}

macro_rules! layout {
    ($($name:ident($($argument:ident: $type:ty)?))*) => {
        $(fn $name<W: ?Sized + io::Write>(&mut self, out: &mut W $(, $argument: $type)?) -> io::Result<()> {
            self.layout.$name(out $(, $argument)?)
        })*
    };
}

impl<L: Formatter> Formatter for DotNet<L> {
    layout! {
        begin_array() end_array() begin_array_value(first: bool) end_array_value()
        begin_object() end_object() begin_object_key(first: bool) begin_object_value() end_object_value()
    }

    fn write_f32<W: ?Sized + io::Write>(&mut self, out: &mut W, value: f32) -> io::Result<()> {
        out.write_all(sb_params::format_f32(value).as_bytes())
    }

    fn write_f64<W: ?Sized + io::Write>(&mut self, out: &mut W, value: f64) -> io::Result<()> {
        out.write_all(sb_params::format_f64(value).as_bytes())
    }

    fn write_string_fragment<W: ?Sized + io::Write>(&mut self, out: &mut W, text: &str) -> io::Result<()> {
        let mut plain = 0;
        for (at, c) in text.char_indices().filter(|(_, c)| self.encoder.escapes(*c)) {
            out.write_all(&text.as_bytes()[plain..at])?;
            for unit in c.encode_utf16(&mut [0; 2]) {
                write!(out, "\\u{unit:04X}")?;
            }
            plain = at + c.len_utf8();
        }
        out.write_all(&text.as_bytes()[plain..])
    }

    fn write_char_escape<W: ?Sized + io::Write>(&mut self, out: &mut W, escape: CharEscape) -> io::Result<()> {
        let text = match escape {
            CharEscape::Quote if self.encoder == Encoder::Default => "\\u0022",
            CharEscape::Quote => "\\\"",
            CharEscape::ReverseSolidus => "\\\\",
            CharEscape::Solidus => "/",
            CharEscape::Backspace => "\\b",
            CharEscape::FormFeed => "\\f",
            CharEscape::LineFeed => "\\n",
            CharEscape::CarriageReturn => "\\r",
            CharEscape::Tab => "\\t",
            CharEscape::AsciiControl(byte) => return write!(out, "\\u{byte:04X}"),
        };
        out.write_all(text.as_bytes())
    }
}

impl Encoder {
    /// Besides the quotation mark, the backslash and control characters.
    fn escapes(self, c: char) -> bool {
        match (self, c as u32) {
            (_, 0x7F) => true,
            (Self::Default, 0..0x80) => matches!(c, '&' | '\'' | '+' | '<' | '>' | '`'),
            (Self::Relaxed, 0..0x80) => false,
            (Self::Default, _) => true,
            (Self::Relaxed, code) => u16::try_from(code).map_or(true, |code| {
                let next = escapes::RELAXED.partition_point(|(first, _)| *first <= code);
                next > 0 && code <= escapes::RELAXED[next - 1].1
            }),
        }
    }
}

/// JSON as it is in a file: numbers keep their text, so that one no Rust type could hold is written back unchanged.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Node {
    Null,
    Bool(bool),
    Number(String),
    Text(String),
    List(Vec<Node>),
    Object(Object),
}

/// In the order of the file. Of two equal keys the last one counts, as in C#.
pub(super) type Object = IndexMap<String, Node>;

impl Serialize for Node {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Null => to.serialize_unit(),
            Self::Bool(value) => to.serialize_bool(*value),
            Self::Number(text) => RawValue::from_string(text.clone()).map_err(serde::ser::Error::custom)?.serialize(to),
            Self::Text(text) => to.serialize_str(text),
            Self::List(items) => items.serialize(to),
            Self::Object(members) => members.serialize(to),
        }
    }
}

/// As deep as `System.Text.Json` reads.
const MAX_DEPTH: usize = 64;

pub(super) fn parse_object(text: &str) -> Result<Object> {
    match parse(serde_json::from_str(without_bom(text))?, 0)? {
        Node::Object(object) => Ok(object),
        _ => Err(AppError::invalid("The file doesn't hold a JSON object")),
    }
}

fn parse(raw: &RawValue, depth: usize) -> Result<Node> {
    let text = raw.get();
    Ok(match text.as_bytes()[0] {
        b'{' | b'[' if depth == MAX_DEPTH => return Err(AppError::invalid("The JSON is nested too deeply")),
        b'{' => {
            let members: IndexMap<String, &RawValue> = serde_json::from_str(text)?;
            let members = members.into_iter().map(|(key, value)| Ok((key, parse(value, depth + 1)?)));
            Node::Object(members.collect::<Result<_>>()?)
        }
        b'[' => {
            let items: Vec<&RawValue> = serde_json::from_str(text)?;
            Node::List(items.into_iter().map(|item| parse(item, depth + 1)).collect::<Result<_>>()?)
        }
        b'"' => Node::Text(serde_json::from_str(text)?),
        b'n' => Node::Null,
        b't' => Node::Bool(true),
        b'f' => Node::Bool(false),
        _ => Node::Number(text.to_owned()),
    })
}

pub(super) fn to_node<T: Serialize + ?Sized>(value: &T) -> Result<Node> {
    let text = write(value, DotNet { layout: CompactFormatter, encoder: Encoder::Relaxed })?;
    parse(serde_json::from_str(&text)?, 0)
}

pub(super) fn to_object<T: Serialize + ?Sized>(value: &T) -> Result<Object> {
    match to_node(value)? {
        Node::Object(object) => Ok(object),
        _ => Err(AppError::internal("Only an object can be a file")),
    }
}

pub(super) fn from_node<T: DeserializeOwned>(node: &Node) -> Result<T> {
    Ok(serde_json::from_str(&serde_json::to_string(node)?)?)
}

/// How the keys of a file are ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Order {
    /// As the type declares them, then those only the file has.
    Declared,
    /// As the file has them, behind this one, and new ones at the end. C# does this for Configuration.json.
    File(&'static str),
}

/// What to write over `theirs`, the file as it is now: what differs between `base` (what we last read or wrote) and
/// `ours`, and the keys the file lacks. `fill` also adds what is missing deeper inside, for the first time a file is
/// written; later that would bring back what the other program removed.
pub(super) fn merge(base: &Object, ours: &Object, theirs: &Object, order: Order, fill: bool) -> Object {
    let mut keys: Vec<&String> = Vec::with_capacity(ours.len() + theirs.len());
    match order {
        Order::Declared => keys.extend(ours.keys().chain(theirs.keys())),
        Order::File(first) => {
            keys.extend(ours.get_key_value(first).map(|(key, _)| key));
            keys.extend(theirs.keys().chain(ours.keys()));
        }
    }

    let mut merged = Object::with_capacity(keys.len());
    for key in keys {
        if merged.contains_key(key) {
            continue;
        }
        let node = match (ours.get(key), theirs.get(key)) {
            (Some(our), None) => our.clone(),
            (Some(our), Some(their)) => merge_node(base.get(key), our, their, fill),
            (None, Some(_)) if base.contains_key(key) => continue, // removed here
            (None, Some(their)) => their.clone(),
            (None, None) => continue,
        };
        merged.insert(key.clone(), node);
    }
    merged
}

fn merge_node(base: Option<&Node>, our: &Node, their: &Node, fill: bool) -> Node {
    let unchanged = base == Some(our);
    match (our, their) {
        (Node::Object(our), Node::Object(their)) if if unchanged { fill } else { !is_vector(our) } => {
            let nothing = Object::new();
            let base = if let Some(Node::Object(base)) = base { base } else { &nothing };
            Node::Object(merge(base, our, their, Order::Declared, fill))
        }
        _ if unchanged => their.clone(),
        _ => our.clone(),
    }
}

/// A colour or position is one value: half of ours and half of theirs would be neither.
fn is_vector(object: &Object) -> bool {
    !object.is_empty() && object.values().all(|node| matches!(node, Node::Number(_)))
}

/// Whether `theirs` has all keys of `ours`, also deeper inside.
pub(super) fn is_complete(ours: &Object, theirs: &Object) -> bool {
    ours.iter().all(|(key, our)| match (our, theirs.get(key)) {
        (_, None) => false,
        (Node::Object(our), Some(Node::Object(their))) => is_complete(our, their),
        _ => true,
    })
}
