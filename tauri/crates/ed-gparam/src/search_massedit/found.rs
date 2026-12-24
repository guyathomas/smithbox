//! What was found (`GparamQueryMatch`).

use std::sync::Arc;

use sb_core::props;
use sb_fields::Value as FieldValue;
use sb_project::vfs::VfsPath;

use super::query::RowPart;
use super::target::{RowSpot, Spot, Spots};
use crate::gparam_core::{Value, ValueRow, ValueType};
use crate::ui::values::parts;

/// The values of an enum with their names, in the order of the enum.
pub(super) type Options = Vec<(String, String)>;

#[derive(Default)]
pub(super) struct Found {
    pub files: Vec<File>,
    /// The groups or fields that matches are, or are in.
    pub places: Vec<Place>,
    pub matches: Vec<Match>,
    /// Whether there are more than were asked for.
    pub is_cut: bool,
}

pub(super) struct File {
    pub path: VfsPath,
    pub name: String,
}

/// A match of its own when it is a file, a group or a field. Otherwise it has the values that were found.
pub(super) struct Place {
    /// The index in [`Found::files`].
    pub file: u32,
    pub group: Option<Named>,
    pub field: Option<Named>,
    /// All values of the field, as they were.
    pub values: Values,
}

pub(super) struct Named {
    pub spot: Spot,
    /// As the user sees it.
    pub name: String,
}

pub(super) struct Values {
    pub value_type: ValueType,
    pub rows: Vec<ValueRow>,
    /// Of the rows. Empty when the file wasn't open.
    pub ids: Vec<u32>,
    pub options: Option<Arc<Options>>,
    /// Whether the file has a time of day for each.
    pub is_timed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Match {
    /// The index in [`Found::places`].
    pub place: u32,
    /// The index of the value in the field.
    pub row: Option<u32>,
}

impl Found {
    pub fn place(&self, found: Match) -> &Place {
        &self.places[found.place as usize]
    }

    pub fn file(&self, found: Match) -> &File {
        &self.files[self.place(found).file as usize]
    }

    pub fn row(&self, found: Match) -> Option<&ValueRow> {
        self.place(found).values.rows.get(found.row? as usize)
    }

    /// `None` for a file.
    pub fn spots(&self, found: Match) -> Option<Spots> {
        let place = self.place(found);
        let row = found.row.zip(self.row(found)).map(|(index, row)| {
            let index = index as usize;
            RowSpot::new(place.values.ids.get(index).copied(), index, row)
        });
        let field = place.field.as_ref().map(|field| field.spot.clone());
        Some(Spots { group: place.group.as_ref()?.spot.clone(), field, row })
    }

    /// The names of the group and field, and the ID. With several files, the file comes first.
    pub fn label(&self, found: Match, with_file: bool) -> String {
        let place = self.place(found);
        let file = &self.file(found).name;
        let Some(group) = &place.group else { return file.clone() };
        let mut label = if with_file { format!("{file}  {}", group.name) } else { group.name.clone() };
        if let Some(field) = &place.field {
            label.push_str("  >  ");
            label.push_str(&field.name);
        }
        if let Some(row) = self.row(found) {
            label.push_str(&format!("  [{}]", row.id));
        }
        label
    }

    /// A part of a value with the name that it has in the enum of its field. `None` for what isn't a value.
    pub fn text(&self, found: Match, part: RowPart) -> Option<String> {
        let place = self.place(found);
        Some(shown(&place.values, self.row(found)?, part))
    }
}

pub(super) fn shown(values: &Values, row: &ValueRow, part: RowPart) -> String {
    match part {
        RowPart::Value => value_shown(values.options.as_deref(), &row.value),
        part => part_text(row, part),
    }
}

pub(super) fn value_shown(options: Option<&Options>, value: &Value) -> String {
    let text = value_text(value);
    match option_name(options, &text) {
        Some(name) => format!("{name} ({text})"),
        None => text,
    }
}

pub(super) fn option_name<'a>(options: Option<&'a Options>, text: &str) -> Option<&'a str> {
    options?.iter().find(|(value, _)| value == text).map(|(_, name)| name.as_str())
}

pub(super) fn part_text(row: &ValueRow, part: RowPart) -> String {
    match part {
        RowPart::Value => value_text(&row.value),
        RowPart::Id => row.id.to_string(),
        RowPart::TimeOfDay => props::format(&FieldValue::F32(row.time_of_day)),
    }
}

/// Vectors and colours as their parts, colours as R, G, B, A (`GparamQueryMatcher.FormatValue`).
pub(super) fn value_text(value: &Value) -> String {
    let parts: Vec<_> = parts(value).iter().map(props::format).collect();
    parts.join(", ")
}
