//! One named object's comparable fields. Positions refer to the file on this side of the merge.
//! Only a selected change outlives the three trees being compared.
use std::collections::HashSet;
use std::sync::Arc;

use crate::behavior_core::{int, value_text, Behavior};
use crate::doc_model::{class_of, gone, same_value, HavokMeta, IndexRole, Place, Step};
use sb_contract::{AppError, Result};
use sb_havok::{ObjectId, Value};

use super::index::{entries, state_key, Entry, Index, Key, Name, DATA};

pub(super) struct Side<'a> {
    pub file: Behavior<'a>,
    pub index: Index,
    pub meta: &'a HavokMeta,
}

#[derive(Debug, PartialEq)]
pub(super) enum Kind {
    Missing,
    Null,
    Ref(Key),
    Object(&'static str, Vec<(String, Tree)>),
    Vector(Vec<Tree>),
    List(Arc<[Entry]>, Vec<Tree>, bool),
    Number(IndexRole, Option<Name>),
    Value(Value),
}

#[derive(Debug)]
pub(super) struct Tree {
    pub place: Option<Place>,
    pub kind: Kind,
}

impl PartialEq for Tree {
    fn eq(&self, other: &Self) -> bool {
        match (&self.kind, &other.kind) {
            (Kind::Value(a), Kind::Value(b)) => same_value(a, b),
            _ => self.kind == other.kind,
        }
    }
}

impl Tree {
    /// A named entry can have changed independently of this parent's reference.
    pub fn names_in_lists(&self) -> bool {
        match &self.kind {
            Kind::List(_, items, _) => {
                items.iter().any(|node| matches!(node.kind, Kind::Ref(_)) || node.names_in_lists())
            }
            Kind::Object(_, fields) => fields.iter().any(|(_, node)| node.names_in_lists()),
            Kind::Vector(items) => items.iter().any(Self::names_in_lists),
            _ => false,
        }
    }

    pub fn text(&self, side: &Side) -> String {
        match &self.kind {
            Kind::Missing => "—".into(),
            Kind::Null | Kind::Number(_, None) => "None".into(),
            Kind::Number(_, Some(name)) => name.to_string(),
            Kind::Ref(key) => key.to_string(),
            Kind::Object(class, _) => (*class).into(),
            Kind::List(_, v, _) | Kind::Vector(v) => format!("{} entries", v.len()),
            Kind::Value(value) => self
                .place
                .as_ref()
                .and_then(|p| p.ty(side.file.document))
                .and_then(|ty| value_text(ty, value))
                .unwrap_or_else(|| "None".into()),
        }
    }
}

impl<'a> Side<'a> {
    pub fn new(file: Behavior<'a>, meta: &'a HavokMeta) -> Self {
        Self { file, index: Index::new(file), meta }
    }

    pub fn variable(&self, i: i32) -> Result<Tree> {
        let file = self.file;
        let listed = file.variable_type(i).is_some_and(|ty| ty.value_list().is_some());
        let parts = [
            ("info", file.variable_info(i)),
            ("bounds", file.variable_bounds(i)),
            ("initial", if listed { file.listed_value(i) } else { file.variable_value(i) }),
        ];
        let mut fields = Vec::new();
        for (name, part) in parts {
            let mut read = Read::new(self, None);
            let tree = match part {
                Some(part) => read.at(part, None, false, 0)?,
                None => Tree { place: None, kind: Kind::Missing },
            };
            fields.push((name.to_string(), tree));
        }
        Ok(Tree { place: None, kind: Kind::Object("variable", fields) })
    }

    pub fn object(&self, key: &Key) -> Result<Tree> {
        let root = &self.index.places[key];
        let mut read = Read::new(self, self.file.owning_state_machine(root));
        read.record(root.clone(), root, 0)
    }
}

struct Read<'a> {
    side: &'a Side<'a>,
    visited: HashSet<ObjectId>,
    machine: Option<Place>,
    remaining: usize,
}

impl<'a> Read<'a> {
    fn new(side: &'a Side, machine: Option<Place>) -> Self {
        Self { side, visited: HashSet::new(), machine, remaining: 1_000_000 }
    }

    fn record(&mut self, place: Place, target: &Place, depth: usize) -> Result<Tree> {
        let file = self.side.file;
        let record = file.record(target).ok_or_else(gone)?;
        let class = class_of(record.ty());
        let mut fields = Vec::new();
        if depth <= 12
            && !DATA.contains(&class.name.as_ref())
            && target.as_object().is_none_or(|id| self.visited.insert(id))
        {
            let roles = self.side.meta.index_fields(file.document.profile.sdk, record.ty());
            let positional = matches!(&*class.name, "hkbManualSelectorGenerator" | "hkbBlenderGenerator");
            for &n in &class.fields {
                let name = class.field_name(n);
                if depth == 0 && matches!(name.as_str(), "m_name" | "m_animationInternalId") {
                    continue;
                }
                let role = roles.iter().find(|(i, _)| *i == n).map(|(_, r)| file.role_in(target, *r));
                let child = target.then(Step::Field(n as u16));
                let number = role.and_then(|role| int(record, &record.ty().fields()[n].name).map(|id| (role, id)));
                fields.push((name, self.at(child, number, positional, depth + 1)?));
            }
        }
        Ok(Tree { place: Some(place), kind: Kind::Object(&class.name, fields) })
    }

    fn at(&mut self, place: Place, number: Option<(IndexRole, i32)>, positional: bool, depth: usize) -> Result<Tree> {
        let file = self.side.file;
        let doc = file.document;
        let too_many = || AppError::refused("This behavior has too many nested values for a merge.");
        self.remaining = self.remaining.checked_sub(1).ok_or_else(too_many)?;
        let kind = if let Some(target) = place.target(doc) {
            if let Some(key) = self.side.index.named.get(&target) {
                Kind::Ref(key.clone())
            } else {
                return self.record(place, &target, depth);
            }
        } else if let Some(list) = place.items(doc) {
            if depth > 24 || list.len() > self.remaining {
                return Err(too_many());
            }
            let mut items = Vec::new();
            for i in 0..list.len() {
                items.push(self.at(place.item(i), None, false, depth + 1)?);
            }
            match entries(file, &place, self.machine.as_ref()) {
                Some(keys) => Kind::List(keys.into(), items, positional),
                None => Kind::Vector(items),
            }
        } else {
            let value = place.value(doc).ok_or_else(gone)?;
            match number {
                Some((IndexRole::State, id)) => match self.machine.as_ref().and_then(|m| state_key(file, m, id)) {
                    Some(state) => Kind::Number(IndexRole::State, Some(state)),
                    None => Kind::Value(value),
                },
                Some((role, id)) => Kind::Number(role, self.side.index.name(role, id).cloned()),
                None if matches!(value, Value::Pointer(None)) => Kind::Null,
                None => Kind::Value(value),
            }
        };
        Ok(Tree { place: Some(place), kind })
    }
}
