use sb_havok::reflection::{ArrayShape, Type, TypeKind};
use sb_havok::HavokDocument;

use crate::doc_model::Place;

/// Where the path of a row leads.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Found {
    pub place: Place,
    /// A row of the matrix there.
    pub row: Option<usize>,
}

/// How many rows the matrices of a type have, and how many parts each.
pub(super) fn matrix_size(ty: Type) -> Option<usize> {
    if ty.kind() != TypeKind::Array {
        return None;
    }
    match ty.array_shape() {
        ArrayShape::Matrix3 => Some(3),
        ArrayShape::Matrix4 => Some(4),
        _ => None,
    }
}

/// Follows a path from an object or record, also through pointers. `None` when there is no such value.
pub(super) fn find(document: &HavokDocument, base: &Place, path: &str) -> Option<Found> {
    let mut found = Found { place: base.clone(), row: None };
    for part in path.split('.') {
        let (name, indices) = part.split_at(part.find('[').unwrap_or(part.len()));
        if found.row.is_some() {
            return None;
        }
        found.place = found.place.target(document)?.field(document, name)?;
        if indices.is_empty() {
            continue;
        }
        for index in indices.strip_prefix('[')?.strip_suffix(']')?.split("][") {
            let index = index.parse().ok()?;
            match matrix_size(found.place.ty(document)?) {
                Some(size) if index < size && found.row.is_none() => found.row = Some(index),
                Some(_) => return None,
                None => found.place = found.place.item(index),
            }
        }
    }
    found.place.exists(document).then_some(found)
}
