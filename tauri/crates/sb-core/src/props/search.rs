use std::collections::HashSet;

use crate::filter::{Candidate, Filter};
use crate::props::FieldOfRow;
use sb_contract::PropertyRow;

/// The search above the properties: for the names of fields, or for values after `val:`.
pub struct PropertySearch {
    filter: Filter,
    is_for_values: bool,
}

impl PropertySearch {
    /// `None` when nothing is searched for.
    pub fn new(text: &str, exact: bool) -> Option<Self> {
        if text.trim().is_empty() {
            return None;
        }
        let values = text.strip_prefix("val:");
        let filter = Filter::parse(values.unwrap_or(text), exact);
        Some(Self { filter, is_for_values: values.is_some() })
    }

    /// Whether a row is found by itself.
    pub fn finds(&self, of: &FieldOfRow, row: &PropertyRow) -> bool {
        self.finds_with_name(of, row, None)
    }

    /// Search the alternative name too, even if the setting hides it.
    pub fn finds_with_name(&self, of: &FieldOfRow, row: &PropertyRow, alternate: Option<&str>) -> bool {
        let matches = |text: &str| self.filter.matches(&Candidate::new(text));
        match self.is_for_values {
            true => of.value.is_some() && matches(&row.cells[0].text.join(", ")),
            // An entry is found with its list
            false => {
                of.index.is_none() && (matches(&of.field.name) || matches(&row.label) || alternate.is_some_and(matches))
            }
        }
    }

    /// Leaves the rows that were found, with what is in them and what they are in. A group that the user closed also stays, or
    /// it couldn't be opened again.
    pub fn filter(rows: Vec<PropertyRow>, found: &HashSet<String>, closed: &[String]) -> Vec<PropertyRow> {
        let mut keep = vec![false; rows.len()];
        // The depth of the group that was found
        let mut inside = None;
        for (index, row) in rows.iter().enumerate() {
            if inside.is_some_and(|depth| row.depth <= depth) {
                inside = None;
            }
            keep[index] = inside.is_some() || found.contains(&row.path) || closed.contains(&row.path);
            if inside.is_none() && found.contains(&row.path) {
                inside = Some(row.depth);
            }
        }
        // From below: the least depth of what is kept after a row, up to the next one at its own depth
        let mut below = u8::MAX;
        for index in (0..rows.len()).rev() {
            let depth = rows[index].depth;
            if below != u8::MAX && depth < below {
                keep[index] = true;
            }
            if keep[index] {
                below = depth;
            }
            if depth == 0 {
                below = u8::MAX;
            }
        }
        rows.into_iter().zip(keep).filter(|(_, keep)| *keep).map(|(row, _)| row).collect()
    }
}
