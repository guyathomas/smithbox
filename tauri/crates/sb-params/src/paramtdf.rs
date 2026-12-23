//! A companion format to PARAM and PARAMDEF that provides friendly names for enumerated value types. Extension: .tdf

use crate::dotnet::NEW_LINE;
use crate::paramdef::DefType;
use crate::Value;
use sb_io::{Error, Result};
use std::fmt::{self, Display};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamTdf {
    /// The identifier of this type.
    pub name: String,

    value_type: DefType,

    /// Named values in this TDF.
    pub entries: Vec<Entry>,
}

/// A named enumerator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Name given to this value.
    pub name: Option<String>,

    /// Value of this entry, of the same type as the TDF.
    pub value: Value,
}

impl Default for ParamTdf {
    fn default() -> Self {
        Self { name: "UNSPECIFIED".into(), value_type: DefType::S32, entries: Vec::new() }
    }
}

impl ParamTdf {
    /// The type of values in this TDF.
    pub fn value_type(&self) -> DefType {
        self.value_type
    }

    /// Fails if the type isn't an integer. Doesn't convert the entries.
    pub fn set_value_type(&mut self, value_type: DefType) -> Result<()> {
        if !matches!(value_type, DefType::S8 | DefType::U8 | DefType::S16 | DefType::U16 | DefType::S32 | DefType::U32)
        {
            return Err(Error::invalid_data(format!(
                "TDF type may only be s8, u8, s16, u16, s32, or u32, but {value_type} was given."
            )));
        }
        self.value_type = value_type;
        Ok(())
    }

    /// The value of the first entry with a name.
    pub fn value(&self, name: &str) -> Option<&Value> {
        self.entries.iter().find(|e| e.name.as_deref() == Some(name)).map(|e| &e.value)
    }

    /// The name of the first entry with a value.
    pub fn name_of(&self, value: &Value) -> Option<&str> {
        self.entries.iter().find(|e| e.value == *value).and_then(|e| e.name.as_deref())
    }

    /// Reads a TDF from From's plaintext format. The files are Shift JIS.
    pub fn from_text(text: &str) -> Result<Self> {
        let mut lines = text.split(['\r', '\n']).filter(|line| !line.is_empty());
        let mut next = || lines.next().ok_or_else(|| Error::invalid_data("The TDF has no name or type."));

        let mut tdf = Self { name: next()?.trim_matches('"').into(), ..Self::default() };
        tdf.set_value_type(DefType::parse(next()?.trim_matches('"'))?)?;

        for line in lines {
            let mut elements = line.split(',');
            let name = elements.next().unwrap_or("");
            let value =
                elements.next().ok_or_else(|| Error::invalid_data(format!("The TDF entry has no value: {line}")))?;
            tdf.entries.push(Entry {
                name: (!name.is_empty()).then(|| name.trim_matches('"').into()),
                value: Value::Text(value.trim_matches('"').into()).convert(tdf.value_type, false)?,
            });
        }
        Ok(tdf)
    }

    /// Writes the TDF in From's plaintext format.
    pub fn to_text(&self) -> String {
        let mut text = format!("\"{}\"{NEW_LINE}\"{}\"{NEW_LINE}", self.name, self.value_type);
        for entry in &self.entries {
            if let Some(name) = &entry.name {
                text += &format!("\"{name}\"");
            }
            text += &format!(",\"{}\"{NEW_LINE}", entry.value);
        }
        text
    }
}

impl Display for ParamTdf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.value_type, self.name)
    }
}

impl Display for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} = {}", self.name.as_deref().unwrap_or("<null>"), self.value)
    }
}
