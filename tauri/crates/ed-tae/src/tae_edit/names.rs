//! How events and values are called in the history, the search and the log.

use sb_scripts::tae::{Event, ParamValue};

use crate::tae_data::TimeActDef;

/// In the history: the type, and the name of the layout if the event has one that fits (`TimeActAction.NameEvent`).
pub fn event_name(def: Option<&TimeActDef>, event: &Event, big_endian: bool) -> String {
    named(event.event_type, def.and_then(|def| def.fitting(event, big_endian)).map(|layout| layout.name.as_str()))
}

/// In lists: with the name of the layout also when it doesn't fit (`TimeActQueryMatcher.GetEventName`).
pub fn event_label(def: Option<&TimeActDef>, event_type: i32) -> String {
    named(event_type, def.and_then(|def| def.event(event_type)).map(|layout| layout.name.as_str()))
}

fn named(event_type: i32, name: Option<&str>) -> String {
    match name {
        Some(name) => format!("[{event_type}] {name}"),
        None => format!("[{event_type}]"),
    }
}

/// As .NET prints it.
pub fn value_text(value: &ParamValue) -> String {
    match value {
        ParamValue::F32Grad(v) => format!("<{}, {}>", ParamValue::F32(v.x), ParamValue::F32(v.y)),
        _ => value.to_string(),
    }
}

/// As `Equals` of .NET, where one that isn't a number is the same as another.
pub fn same_value(a: &ParamValue, b: &ParamValue) -> bool {
    let same = |a: f64, b: f64| a == b || a.is_nan() && b.is_nan();
    match (a, b) {
        (ParamValue::F32(a), ParamValue::F32(b)) => same(f64::from(*a), f64::from(*b)),
        (ParamValue::F64(a), ParamValue::F64(b)) => same(*a, *b),
        (ParamValue::F32Grad(a), ParamValue::F32Grad(b)) => {
            same(f64::from(a.x), f64::from(b.x)) && same(f64::from(a.y), f64::from(b.y))
        }
        _ => a == b,
    }
}
