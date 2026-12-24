//! The parameters of events without a layout that fits, as hex. A row keeps its length: the game reads as many bytes as the type
//! has.

use sb_contract::{Action, AppError, Project, PropertyRow, Result, Widget};
use sb_scripts::tae::Event;

use super::grid::Grid;
use crate::tae_data::{TimeActAssets, TimeActBanks};
use crate::tae_edit::actions::EditEvents;
use crate::tae_edit::numbers::float_text;
use crate::tae_edit::words;

const BYTES_PER_ROW: usize = 16;
pub(super) const PREFIX: &str = "Bytes/";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ")
}

pub(super) fn add_rows(grid: &mut Grid, event: &Event, big_endian: bool) {
    for (row, bytes) in event.parameter_bytes.chunks(BYTES_PER_ROW).enumerate() {
        let offset = row * BYTES_PER_ROW;
        let mut help = vec![grid.text("TAE_PropertiesWindow_Raw_Row_TT")];
        help.extend(bytes.as_chunks::<4>().0.iter().enumerate().map(|(at, four)| {
            let whole = if big_endian { u32::from_be_bytes(*four) } else { u32::from_le_bytes(*four) };
            let float = float_text(f32::from_bits(whole));
            format!("+{:02X}: u32 {whole}  s32 {}  f32 {float}", offset + at * 4, whole.cast_signed())
        }));
        grid.rows.push(PropertyRow {
            label: format!("+{offset:02X}"),
            help: help.join("\n"),
            ..PropertyRow::new(format!("{PREFIX}{offset}"), Widget::Bytes, hex(bytes))
        });
    }
}

fn parse(text: &str) -> Option<Vec<u8>> {
    let digits: Vec<_> = text.chars().filter(|c| !c.is_whitespace()).collect();
    let (pairs, rest) = digits.as_chunks::<2>();
    let digit = |c: char| c.to_digit(16).map(|digit| digit as u8);
    let bytes = pairs.iter().map(|[high, low]| Some(digit(*high)? << 4 | digit(*low)?));
    bytes.collect::<Option<Vec<_>>>().filter(|_| rest.is_empty())
}

/// Puts a row of bytes into all of these events that have no layout either and as many bytes as the first.
pub(super) fn edit(
    project: &Project,
    view: u32,
    events: &[u32],
    offset: &str,
    text: &str,
) -> Result<Option<Box<dyn Action>>> {
    let banks = project.parts.get::<TimeActBanks>()?;
    let assets = project.parts.get::<TimeActAssets>()?;
    let first = events.first().ok_or_else(|| AppError::invalid("An edit needs an event"))?;
    let bytes = &banks.find_event(*first)?.3.data.parameter_bytes;
    let offset = offset.parse::<usize>().ok().filter(|offset| *offset < bytes.len());
    let offset = offset.ok_or_else(|| AppError::not_found("The event has no such bytes"))?;
    let end = bytes.len().min(offset + BYTES_PER_ROW);
    let row = parse(text).filter(|row| row.len() == end - offset).ok_or_else(|| {
        AppError::invalid(words(project, "TAE_PropertiesWindow_Raw_Invalid", &[&text, &(end - offset)]))
    })?;
    let mut changed = Vec::new();
    for event in events {
        let (source, entry, _, found) = banks.find_event(*event)?;
        let has_layout =
            assets.def(&source.name).is_some_and(|def| def.fitting(&found.data, entry.big_endian()).is_some());
        if !has_layout && found.data.parameter_bytes.len() == bytes.len() {
            let mut bytes = found.data.parameter_bytes.clone();
            bytes[offset..end].copy_from_slice(&row);
            changed.push((*event, bytes));
        }
    }
    let action = EditEvents::bytes(project, view, &changed)?;
    Ok(action.map(|action| Box::new(action) as Box<dyn Action>))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_are_typed_with_or_without_spaces() {
        assert_eq!(parse("0A ff\t10"), Some(vec![10, 255, 16]));
        assert_eq!(parse("0Aff10"), Some(vec![10, 255, 16]));
        assert_eq!([parse("0A f"), parse("0x10"), parse("é1")], [None, None, None]);
    }
}
