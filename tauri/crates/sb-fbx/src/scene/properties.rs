//! The `Properties70` of objects.

use crate::node::{FbxNode, FbxValue};
use indexmap::IndexMap;
use sb_io::Vector3;
use std::sync::Arc;

/// The value of a property: its numbers, or its text.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FbxPropertyValue {
    /// `Lcl Translation`, `enum`, `Number` and others.
    pub kind: String,
    pub numbers: Vec<f64>,
    pub text: Option<String>,
}

impl FbxPropertyValue {
    fn vector(&self) -> Option<Vector3> {
        match self.numbers[..] {
            [x, y, z, ..] => Some(Vector3::new(x as f32, y as f32, z as f32)),
            _ => None,
        }
    }
}

/// An object's own properties and those of the template that all objects of its type share.
#[derive(Debug, Clone, Default)]
pub struct FbxProperties {
    own: IndexMap<String, FbxPropertyValue>,
    template: Arc<IndexMap<String, FbxPropertyValue>>,
}

impl FbxProperties {
    pub(super) fn read(node: &FbxNode, template: &Arc<IndexMap<String, FbxPropertyValue>>) -> Self {
        Self { own: read_properties(node), template: template.clone() }
    }

    pub fn get(&self, name: &str) -> Option<&FbxPropertyValue> {
        self.own.get(name).or_else(|| self.template.get(name))
    }

    /// All properties, those of the template first.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &FbxPropertyValue)> {
        let shared = self.template.iter().map(|(name, value)| (&**name, self.own.get(name).unwrap_or(value)));
        let own = self.own.iter().filter(|(name, _)| !self.template.contains_key(*name));
        shared.chain(own.map(|(name, value)| (&**name, value)))
    }

    pub(crate) fn number(&self, name: &str, default: f64) -> f64 {
        first_number(self.get(name)).unwrap_or(default)
    }

    pub(crate) fn vector(&self, name: &str, default: Vector3) -> Vector3 {
        self.get(name).and_then(FbxPropertyValue::vector).unwrap_or(default)
    }
}

pub(super) fn first_number(property: Option<&FbxPropertyValue>) -> Option<f64> {
    property?.numbers.first().copied()
}

/// The properties of a node, each a `P: name, type, label, flags, values...`.
pub(super) fn read_properties(node: &FbxNode) -> IndexMap<String, FbxPropertyValue> {
    let mut properties = IndexMap::new();
    for property in node.child("Properties70").into_iter().flat_map(|n| n.children_named("P")) {
        let [name, kind, _label, _flags, values @ ..] = &property.properties[..] else {
            continue;
        };
        let value = FbxPropertyValue {
            kind: kind.as_text().into_owned(),
            numbers: values.iter().filter_map(|v| v.as_f64()).collect(),
            text: values.iter().find_map(|v| match &v.value {
                FbxValue::String(text) => Some(text.clone()),
                _ => None,
            }),
        };
        properties.insert(name.as_text().into_owned(), value);
    }
    properties
}
