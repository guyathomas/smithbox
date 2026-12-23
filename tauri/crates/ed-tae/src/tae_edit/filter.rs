//! The filter above the graph (`TimeActEventFilter.cs`).

use sb_io::encoding::to_lower_invariant;
use sb_scripts::tae::{Event, ParamValue, ParameterTemplate};

use super::numbers::{parse_float, parse_number};
use crate::tae_data::TimeActDef;

/// Finds events by their name, type and values: `Weapon`, `[96]`, `100`, `SpEffectId 100`, `Flag Type = 5`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventFilter {
    /// Without the spaces around it. The names are in lower case, as is this.
    query: String,
    /// A field, or nothing for any, and its value.
    value: Option<(String, String)>,
    /// Only a value is looked for: a lone number doesn't also find every event with it in its name or type.
    is_number: bool,
}

impl EventFilter {
    pub fn new(text: &str) -> Self {
        let query = text.trim();
        let field = |(name, value): (&str, &str)| (to_lower_invariant(name.trim()), value.trim().to_owned());
        // The last word is the value, and the rest is the field. With `=`, so is everything after it
        let value = match query.split_once('=').or_else(|| query.rsplit_once([' ', '\t'])) {
            Some(parts) => Some(field(parts)).filter(|(name, value)| !name.is_empty() && !value.is_empty()),
            None => Some((String::new(), query.to_owned())),
        };
        Self {
            query: to_lower_invariant(query),
            is_number: value.as_ref().is_some_and(|(name, value)| name.is_empty() && parse_number(value).is_some()),
            value,
        }
    }

    pub fn is_active(&self) -> bool {
        !self.query.is_empty()
    }

    /// `label` is what the graph calls the event: [`event_label`](super::event_label).
    pub fn matches(&self, def: Option<&TimeActDef>, event: &Event, big_endian: bool, label: &str) -> bool {
        if !self.is_active() {
            return true;
        }
        let has_value = |(name, value): &(String, String)| has_value(def, event, big_endian, name, value);
        self.value.as_ref().is_some_and(has_value) || !self.is_number && to_lower_invariant(label).contains(&self.query)
    }
}

fn has_value(def: Option<&TimeActDef>, event: &Event, big_endian: bool, name: &str, text: &str) -> bool {
    let Some((def, (layout, values))) = def.and_then(|def| Some((def, def.parameters(event, big_endian)?))) else {
        return false;
    };
    let contains = |text: &str| to_lower_invariant(text).contains(name);
    let is_named = |parameter: &ParameterTemplate| {
        let annotation = || def.annotation(event.event_type, &parameter.name);
        contains(&parameter.name) || annotation().is_some_and(|annotation| contains(&annotation.name))
    };
    layout.parameters.iter().any(|(key, parameter)| {
        let value = values.get(key).filter(|_| parameter.value_to_assert.is_none());
        value.is_some_and(|value| is_named(parameter) && is_value(parameter, value, text))
    })
}

fn is_value(parameter: &ParameterTemplate, value: &ParamValue, text: &str) -> bool {
    // As the properties show it: hex digits, names of an enum, True or False
    if to_lower_invariant(&parameter.format_value(value)) == to_lower_invariant(text) {
        return true;
    }
    let integer = || text.parse::<i64>().ok();
    match value {
        // As floats, so that 0.1 is the one next to it
        ParamValue::F32(value) => parse_float(text) == Some(*value),
        ParamValue::F64(value) => parse_number(text) == Some(*value),
        ParamValue::B(value) => text == if *value { "1" } else { "0" },
        ParamValue::U8(value) => integer() == Some(i64::from(*value)),
        ParamValue::S8(value) => integer() == Some(i64::from(*value)),
        ParamValue::U16(value) => integer() == Some(i64::from(*value)),
        ParamValue::S16(value) => integer() == Some(i64::from(*value)),
        ParamValue::U32(value) => integer() == Some(i64::from(*value)),
        ParamValue::S32(value) => integer() == Some(i64::from(*value)),
        ParamValue::S64(value) => integer() == Some(*value),
        ParamValue::U64(value) => text.parse() == Ok(*value),
        ParamValue::F32Grad(_) | ParamValue::Aob(_) => false,
    }
}
