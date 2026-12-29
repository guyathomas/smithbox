use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::Arc;

use sb_fields::{Object, Value};

use super::fields::{EntryFields, FieldInfo, Layouts, QueryField};

/// All fields of a matched entry as they were when it was found (`MsbQueryMatch.Fields`).
///
/// A mass edit can match a hundred thousand entries with a hundred fields each. Most values are the same in all of
/// them, so entries with the same fields share the values of the first, and only have their own where they differ.
#[derive(Debug, Clone, PartialEq)]
pub struct KeptFields {
    shared: Arc<Shared>,
    /// By the position of the field, in order.
    own: Box<[(u32, Value)]>,
}

#[derive(Debug, PartialEq)]
struct Shared {
    fields: Vec<QueryField>,
    by_path: HashMap<Box<str>, usize>,
}

impl KeptFields {
    pub fn len(&self) -> usize {
        self.shared.fields.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The fields in their order.
    pub fn iter(&self) -> impl Iterator<Item = (&Arc<FieldInfo>, &Value)> {
        let mut own = self.own.iter().peekable();
        self.shared.fields.iter().enumerate().map(move |(index, field)| {
            let own = own.next_if(|(at, _)| *at as usize == index);
            (&field.info, own.map_or(&field.value, |(_, value)| value))
        })
    }

    pub fn get(&self, path: &str) -> Option<(&Arc<FieldInfo>, &Value)> {
        let index = *self.shared.by_path.get(path)?;
        let field = self.shared.fields.get(index)?;
        let own = self.own.binary_search_by_key(&index, |(at, _)| *at as usize).ok();
        Some((&field.info, own.and_then(|own| self.own.get(own)).map_or(&field.value, |(_, value)| value)))
    }

    /// Walk the same fields as the search, including new or removed array elements.
    /// Reuse the layouts across entries, without parsing a path for each value.
    pub(super) fn matches(&self, object: &dyn Object, layouts: &mut Layouts) -> bool {
        let mut reviewed = self.iter();
        let result = layouts.visit(object, &mut |field| {
            let Some((info, old)) = reviewed.next() else { return ControlFlow::Break(()) };
            if info.path == field.info().path && info.ty == field.info().ty && is_identical(old, &field.value()) {
                ControlFlow::Continue(())
            } else {
                ControlFlow::Break(())
            }
        });
        result.is_continue() && reviewed.next().is_none()
    }

    /// Whether the two have the same fields. Many matches of a mass edit do, so that what depends on the fields alone
    /// needs to be worked out once.
    pub(super) fn has_fields_of(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.shared, &other.shared)
    }

    pub(super) fn infos(&self) -> impl Iterator<Item = &Arc<FieldInfo>> {
        self.shared.fields.iter().map(|field| &field.info)
    }
}

/// Keeps the fields of entries.
#[derive(Default)]
pub(super) struct Keeper {
    shared: Vec<Arc<Shared>>,
    /// The fields of the entry at hand, to make no new list for each.
    fields: Vec<QueryField>,
}

impl Keeper {
    pub fn keep(&mut self, entry: &mut EntryFields) -> KeptFields {
        self.fields.clear();
        entry.visit(&mut |field| {
            self.fields.push(field.to_owned());
            ControlFlow::Continue(())
        });
        // The infos are made once, so the same field is the same allocation
        let is_same = |shared: &Shared| {
            shared.fields.len() == self.fields.len()
                && shared.fields.iter().zip(&self.fields).all(|(a, b)| Arc::ptr_eq(&a.info, &b.info))
        };
        if let Some(shared) = self.shared.iter().find(|shared| is_same(shared)) {
            let differing = shared.fields.iter().zip(self.fields.drain(..)).enumerate();
            let differing = differing.filter(|(_, (shared, own))| !is_identical(&shared.value, &own.value));
            let own = differing.map(|(index, (_, own))| (index as u32, own.value)).collect();
            return KeptFields { shared: shared.clone(), own };
        }
        let fields = std::mem::take(&mut self.fields);
        let mut by_path = HashMap::with_capacity(fields.len());
        for (index, field) in fields.iter().enumerate() {
            by_path.entry(field.info.path.as_str().into()).or_insert(index);
        }
        let shared = Arc::new(Shared { fields, by_path });
        self.shared.push(shared.clone());
        KeptFields { shared, own: [].into() }
    }
}

/// 0 and -0 are equal, but don't look the same.
fn is_identical(a: &Value, b: &Value) -> bool {
    a == b && signs(a) == signs(b)
}

/// The signs of the floats in a value, as bits.
fn signs(value: &Value) -> u8 {
    let bits = |floats: &[f32]| floats.iter().fold(0, |bits, float| bits << 1 | u8::from(float.is_sign_negative()));
    match value {
        Value::F32(value) => bits(&[*value]),
        Value::F64(value) => value.is_sign_negative().into(),
        Value::Vector2(v) => bits(&[v.x, v.y]),
        Value::Vector3(v) => bits(&[v.x, v.y, v.z]),
        Value::Vector4(v) => bits(&[v.x, v.y, v.z, v.w]),
        Value::Quaternion(v) => bits(&[v.x, v.y, v.z, v.w]),
        _ => 0,
    }
}
