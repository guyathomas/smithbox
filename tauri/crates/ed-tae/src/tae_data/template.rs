//! Events and their layouts. A layout only counts for an event when it writes the very bytes back that it read: the
//! layouts aren't complete, and what one has wrong would be lost on save (`TimeActEntry.TryPreviewForcedTemplate`).

use sb_scripts::tae::{Event, EventTemplate};

use super::Text;

/// A byte that putting a layout on an event anyway changes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ByteChange {
    pub offset: usize,
    /// `None` after the end of the event's data.
    pub old: Option<u8>,
    /// `None` after the end of the layout, where the byte goes.
    pub new: Option<u8>,
    /// The name of the parameter it is in, or its place, such as `#3`.
    pub field: Option<String>,
    /// The layout always has the same value there.
    pub is_fixed: bool,
}

/// The parameters as the layout writes them back: what an event gets that it is put on.
pub fn forced_bytes(event: &Event, layout: &EventTemplate, big_endian: bool) -> sb_io::Result<Vec<u8>> {
    layout.write_parameters(&layout.read_parameters(&event.parameter_bytes, big_endian)?, big_endian)
}

/// The places where the bytes differ. Zeros at the end don't count, as they are padding.
fn differences<'a>(old: &'a [u8], new: &'a [u8]) -> impl Iterator<Item = (usize, Option<u8>, Option<u8>)> + 'a {
    let all = (0..old.len().max(new.len())).map(|at| (at, old.get(at).copied(), new.get(at).copied()));
    all.filter(|(_, old, new)| old.unwrap_or(0) != new.unwrap_or(0))
}

/// Why an event has no layout, for the user. `None` when it fits after all.
pub fn why_no_layout(event: &Event, layout: Option<&EventTemplate>, big_endian: bool, text: &Text) -> Option<String> {
    let Some(layout) = layout else {
        return Some(text("TAE_TemplateFit_No_Template", &[&event.event_type.to_string()]));
    };
    let written = match forced_bytes(event, layout, big_endian) {
        Ok(written) => written,
        Err(error) => return Some(text("TAE_TemplateFit_Failed", &[&layout.name, &first_line(&error)])),
    };
    let (at, old, new) = differences(&event.parameter_bytes, &written).next()?;
    let hex = |byte: Option<u8>| format!("{:02X}", byte.unwrap_or(0));
    let (length, count) = (event.parameter_bytes.len().to_string(), layout.byte_count().to_string());
    let arguments = [&layout.name, &format!("0x{at:X}"), &hex(old), &hex(new), &length, &count];
    Some(text("TAE_TemplateFit_Mismatch", &arguments.map(String::as_str)))
}

/// What putting a layout on an event anyway changes, or why it can't be read with it.
pub fn preview_forced(event: &Event, layout: &EventTemplate, big_endian: bool) -> Result<Vec<ByteChange>, String> {
    let written = forced_bytes(event, layout, big_endian).map_err(|error| first_line(&error))?;
    let mut end = 0;
    let fields = layout.parameters.values().enumerate().map(|(index, parameter)| {
        end += parameter.byte_count();
        // One without a name has its place as the key
        let name = if parameter.name.is_empty() { format!("#{index}") } else { parameter.name.clone() };
        (end, name, parameter.value_to_assert.is_some())
    });
    let fields: Vec<_> = fields.collect();
    let change = |(offset, old, new)| {
        let field = fields.iter().find(|(end, ..)| offset < *end);
        let is_fixed = field.is_some_and(|(.., is_fixed)| *is_fixed);
        ByteChange { offset, old, new, field: field.map(|(_, name, _)| name.clone()), is_fixed }
    };
    Ok(differences(&event.parameter_bytes, &written).map(change).collect())
}

fn first_line(error: &sb_io::Error) -> String {
    error.to_string().lines().next().unwrap_or_default().to_owned()
}
