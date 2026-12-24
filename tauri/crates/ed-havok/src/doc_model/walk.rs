use std::collections::{HashMap, HashSet};

use sb_havok::reflection::{ArrayShape, Type, TypeKind};
use sb_havok::{Items, ObjectId, Record, Value};

use super::classes::{class_of, Link};
use super::place::{Objects, Place, Step};

/// In which order the objects of a file are found. When several values lead to one, it is found where it comes up first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// Each object, then all that is below its first field, then below the second, in the order that the editors show the fields
    /// in (`HavokTreeSearch.cs` with `HavokPropertyCache`).
    Shown,
    /// The same, with the fields in the order of the classes, the most derived first (`HavokTreeSearch.cs` alone).
    Declared,
    /// Like `Shown`, but from the last field to the first (the stacks of `HavokFileOutline.cs` and `HavokFieldCompare.cs`).
    Backwards,
    /// Like `Declared`, but from the last field to the first (the stacks of the paste into another file).
    DeclaredBackwards,
}

/// Goes through what an object leads to, itself included. An object comes up once, a record that is stored in another at its place.
pub struct Walk<'a, O> {
    objects: &'a O,
    order: Order,
    /// Lists in lists aren't looked into by the outline.
    nested: bool,
    stack: Vec<(Place, &'a Record)>,
    visited: HashSet<ObjectId>,
    /// Which records that are stored in others are left out.
    wanted: Option<Wanted<'a>>,
}

impl<'a, O: Objects> Walk<'a, O> {
    pub fn new(objects: &'a O, start: impl Into<Place>, order: Order) -> Self {
        let start = start.into();
        let record = start.record(objects);
        let stack = record.map(|record| (start, record)).into_iter().collect();
        Self { objects, order, nested: true, stack, visited: HashSet::new(), wanted: None }
    }

    /// Leaves out records in others that aren't of a class, and lead to nothing that is. Those of a mesh can be millions.
    #[must_use]
    pub fn only(mut self, identity: &'a str) -> Self {
        self.wanted = Some(Wanted::new(identity));
        self
    }

    #[must_use]
    pub(super) fn without_nested_lists(mut self) -> Self {
        self.nested = false;
        self
    }
}

impl<'a, O: Objects> Iterator for Walk<'a, O> {
    type Item = (Place, &'a Record);

    fn next(&mut self) -> Option<Self::Item> {
        let (place, record) = loop {
            let (place, record) = self.stack.pop()?;
            if place.as_object().is_none_or(|object| self.visited.insert(object)) {
                break (place, record);
            }
        };
        let class = class_of(record.ty());
        let declared = matches!(self.order, Order::Declared | Order::DeclaredBackwards);
        let links = if declared { &class.declared_links } else { &class.links };
        let start = self.stack.len();
        for_children(self.objects, &place, record, links, self.nested, &mut self.wanted, &mut |place, record| {
            self.stack.push((place, record));
        });
        if !matches!(self.order, Order::Backwards | Order::DeclaredBackwards) {
            self.stack[start..].reverse();
        }
        Some((place, record))
    }
}

/// Every object and record of a class, or of one that inherits from it, that an object leads to (`HavokTreeSearch.FindAll`).
pub fn find_all(objects: &impl Objects, start: impl Into<Place>, identity: &str) -> Vec<Place> {
    let walk = Walk::new(objects, start, Order::Shown).only(identity);
    walk.filter(|(_, record)| record.ty().is_a(identity)).map(|(place, _)| place).collect()
}

/// Each object and record that a record has in its fields and lists, in the order that the editors show them in. An object that is
/// there more than once is given each time. Lists in lists aren't looked into.
pub fn for_each_child<'a>(
    objects: &'a impl Objects,
    place: &Place,
    record: &'a Record,
    mut child: impl FnMut(Place, &'a Record),
) {
    for_children(objects, place, record, &class_of(record.ty()).links, false, &mut None, &mut child);
}

/// Calls a function with each object and record that a record has in the fields.
pub(super) fn for_children<'a>(
    objects: &'a impl Objects,
    place: &Place,
    record: &'a Record,
    links: &[Link],
    nested: bool,
    wanted: &mut Option<Wanted>,
    child: &mut impl FnMut(Place, &'a Record),
) {
    if links.is_empty() {
        return;
    }
    let values: Vec<_> = record.fields().map(|(_, value)| value).collect();
    let mut has_all = |ty: Type<'static>| wanted.as_mut().is_none_or(|wanted| wanted.leads(ty));
    for link in links {
        let place = || place.then(Step::Field(link.field));
        match values[usize::from(link.position)] {
            Value::Record(stored) if has_all(stored.ty()) => child(place(), stored),
            Value::Pointer(Some(id)) => {
                if let Some(object) = objects.object(*id) {
                    child((*id).into(), object);
                }
            }
            Value::Array(array) => in_items(objects, &place(), &array.items, nested, &mut has_all, child),
            _ => {}
        }
    }
}

fn in_items<'a>(
    objects: &'a impl Objects,
    list: &Place,
    items: &'a Items,
    nested: bool,
    has_all: &mut impl FnMut(Type<'static>) -> bool,
    child: &mut impl FnMut(Place, &'a Record),
) {
    match items {
        Items::Records(records) if records.first().is_some_and(|record| has_all(record.ty())) => {
            for (index, record) in records.iter().enumerate() {
                child(list.item(index), record);
            }
        }
        Items::Values(values) => {
            for (index, value) in values.iter().enumerate() {
                match value {
                    Value::Pointer(Some(id)) => {
                        if let Some(object) = objects.object(*id) {
                            child((*id).into(), object);
                        }
                    }
                    Value::Array(array) if nested => {
                        in_items(objects, &list.item(index), &array.items, nested, has_all, child);
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

/// Tells which records can be left out of a search: those without pointers, that aren't of the class and have none of it in them.
pub(super) struct Wanted<'a> {
    identity: &'a str,
    known: HashMap<usize, bool>,
}

impl<'a> Wanted<'a> {
    pub fn new(identity: &'a str) -> Self {
        Self { identity, known: HashMap::new() }
    }

    fn leads(&mut self, ty: Type<'static>) -> bool {
        let key = |ty: Type| std::ptr::from_ref(ty.data()) as usize;
        if let Some(leads) = self.known.get(&key(ty)) {
            return *leads;
        }
        let mut seen = HashSet::from([key(ty)]);
        let mut open = vec![ty];
        let mut leads = false;
        while let Some(ty) = open.pop() {
            match ty.kind() {
                TypeKind::Pointer => leads = true,
                TypeKind::Array if ty.array_shape() == ArrayShape::Any => leads = true,
                TypeKind::Array => open.extend(ty.inherited_sub_type().filter(|ty| seen.insert(key(*ty)))),
                TypeKind::Record if ty.is_a(self.identity) => leads = true,
                TypeKind::Record => {
                    let fields = ty.fields().iter().filter(|field| field.is_serialized());
                    open.extend(fields.map(|field| ty.field_type(field)).filter(|ty| seen.insert(key(*ty))));
                }
                _ => {}
            }
            if leads {
                break;
            }
        }
        self.known.insert(key(ty), leads);
        leads
    }
}
