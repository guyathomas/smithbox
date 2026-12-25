use std::collections::HashMap;

use sb_core::filter::{Candidate, Filter};
use sb_core::props::format;
use sb_fields::Value as Plain;
use sb_havok::reflection::{ArrayShape, Type, TypeKind};
use sb_havok::{HavokDocument, Items, Value};

use super::paths::matrix_size;
use super::rows::{Entry, Fields};
use super::values::Kind;
use crate::doc_model::{item, Place};

/// Objects deeper than this aren't looked into.
const DEEPEST: usize = 512;

/// The search above the properties: for the names of fields, or for values after `val:`.
pub(super) struct Search {
    filter: Filter,
    is_for_values: bool,
    /// Whether an object or record has a field that is found, or anything below it does.
    found: HashMap<Place, bool>,
    /// By the class and the number of the field.
    names: HashMap<(usize, usize), bool>,
}

impl Search {
    /// `None` when nothing is searched for.
    pub fn new(text: &str, exact: bool) -> Option<Self> {
        if text.trim().is_empty() {
            return None;
        }
        let values = text.strip_prefix("val:");
        let filter = Filter::parse(values.unwrap_or(text), exact);
        Some(Self { filter, is_for_values: values.is_some(), found: HashMap::new(), names: HashMap::new() })
    }

    /// Whether a field is found by its name, and so with all that is in it.
    pub fn finds_name(&mut self, entry: &Entry) -> bool {
        if self.is_for_values {
            return false;
        }
        let key = (std::ptr::from_ref(entry.of.data()) as usize, entry.field);
        let filter = &self.filter;
        *self.names.entry(key).or_insert_with(|| {
            filter.matches(&Candidate::new(&entry.name)) || filter.matches(&Candidate::new(&entry.label))
        })
    }

    fn finds_value(&self, kind: &Kind, value: &Value, row: Option<usize>) -> bool {
        self.is_for_values
            && kind.read(value, row).is_some_and(|parts| self.filter.matches(&Candidate::new(&text(&parts))))
    }

    /// Whether anything in a value is found: itself, or a field below it.
    pub fn finds_in(&mut self, fields: &Fields, at: &Place, ty: Type<'static>, depth: usize) -> bool {
        let document = fields.document;
        if let Some(kind) = Kind::of(ty) {
            return self.is_for_values && at.value(document).is_some_and(|value| self.finds_value(&kind, &value, None));
        }
        match ty.kind() {
            TypeKind::Record | TypeKind::Pointer => self.finds_below(fields, at, depth),
            TypeKind::Array => match ty.array_shape() {
                ArrayShape::Any => self.finds_below(fields, at, depth),
                ArrayShape::PropertyBag => false,
                _ => match matrix_size(ty) {
                    Some(size) => (0..size).any(|row| self.finds_row(document, at, size, row)),
                    None => self.finds_items(fields, at, ty, depth),
                },
            },
            _ => false,
        }
    }

    /// Whether a row of a matrix is found.
    pub fn finds_row(&self, document: &HavokDocument, at: &Place, size: usize, row: usize) -> bool {
        let value = || at.value(document);
        self.is_for_values && value().is_some_and(|value| self.finds_value(&Kind::of_row(size), &value, Some(row)))
    }

    fn finds_items(&mut self, fields: &Fields, at: &Place, ty: Type<'static>, depth: usize) -> bool {
        let Some((items, element)) = at.items(fields.document).zip(ty.inherited_sub_type()) else { return false };
        match Kind::of(element) {
            Some(_) if !self.is_for_values => false,
            Some(kind) => {
                let is_found = |index| item(items, index).is_some_and(|value| self.finds_value(&kind, &value, None));
                (0..items.len()).any(is_found)
            }
            None => (0..items.len()).any(|index| self.finds_in(fields, &at.item(index), element, depth)),
        }
    }

    /// Whether an object or record has a field that is found, itself or below it.
    fn finds_below(&mut self, fields: &Fields, at: &Place, depth: usize) -> bool {
        let Some(object) = at.target(fields.document) else { return false };
        if let Some(found) = self.found.get(&object) {
            return *found;
        }
        // First, so that a cycle counts as nothing found
        self.found.insert(object.clone(), false);
        let found = depth < DEEPEST
            && fields.of(&object).iter().any(|entry| {
                self.finds_name(entry) || self.finds_in(fields, &object.then(entry.step()), entry.ty, depth + 1)
            });
        self.found.insert(object, found);
        found
    }
}

/// The parts of a value as they are written, for a search.
fn text(parts: &[Plain]) -> String {
    parts.iter().map(format).collect::<Vec<_>>().join(", ")
}

/// Whether a value leads to an object, or something in it does.
pub(super) fn leads_to_objects(value: &Value) -> bool {
    match value {
        Value::Pointer(pointer) => pointer.is_some(),
        Value::PointedValues(_) => true,
        Value::Record(record) => record.fields().any(|(_, value)| leads_to_objects(value)),
        Value::Array(array) => match &array.items {
            Items::Records(records) => records.iter().any(|r| r.fields().any(|(_, value)| leads_to_objects(value))),
            Items::Values(values) => values.iter().any(leads_to_objects),
            _ => false,
        },
        _ => false,
    }
}
