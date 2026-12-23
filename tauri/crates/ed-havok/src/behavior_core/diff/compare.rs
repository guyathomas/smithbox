use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::sync::Arc;

use sb_havok::reflection::Type;
use sb_havok::{HavokDocument, Items, ObjectId, Record, Value};

use super::value_text::value_text;
use super::{BehaviorChange, ChangeStatus, FieldChange, FieldText, Revert, Subject};
use crate::behavior_core::Behavior;
use crate::doc_model::{class_of, item, same_value, HavokMeta, IndexRole, Place, Step};

/// How many objects without a name are looked through below one with a name.
const MAX_DEPTH: usize = 8;

/// Their lists of events and variables are compared by themselves.
const NOT_NAMED: [&str; 2] = ["hkbBehaviorGraphStringData", "hkbBehaviorGraphData"];

/// What the user knows the kinds, the bounds and the first values of the variables as.
const VARIABLE_LISTS: [&str; 3] = ["info", "bounds", "initial"];

impl Behavior<'_> {
    /// What a behavior file adds, removes and changes against the game's (`HavokBehaviorDiff.cs`): its events, then its
    /// variables, then its objects.
    ///
    /// They are paired by what they are and not by where they are, so that a new state doesn't change all behind it: events and
    /// variables by name, objects by class and name. Of several with the same name the first goes with the first, the second
    /// with the second. Fields with the number of an event or a variable are compared by its name. An object without a name
    /// is a part of the one with a name that leads to it. Both files must be of the same game.
    pub fn changes_since(&self, original: &Behavior, meta: &HavokMeta) -> Vec<BehaviorChange> {
        let (ours, theirs) = (Side::new(self), Side::new(original));
        let mut diff = Diff { ours: &ours, theirs: &theirs, meta, fields_of: HashMap::new(), found: Fields::default() };
        let mut changes = Vec::new();
        diff.compare_events(&mut changes);
        diff.compare_variables(&mut changes);
        diff.compare_objects(&mut changes);
        changes
    }
}

/// A list of names, with which copy of its name each one is.
struct Copies<'a> {
    names: Vec<(&'a str, usize)>,
    indices: HashMap<&'a str, Vec<usize>>,
}

impl<'a> Copies<'a> {
    fn new(behavior: &Behavior<'a>, role: IndexRole) -> Self {
        let mut copies = Self { names: Vec::new(), indices: HashMap::new() };
        for (index, name) in behavior.names(role).iter().flat_map(|names| names.iter()).enumerate() {
            let indices = copies.indices.entry(name).or_default();
            copies.names.push((name, indices.len()));
            indices.push(index);
        }
        copies
    }

    fn get(&self, index: i32) -> Option<(&'a str, usize)> {
        self.names.get(usize::try_from(index).ok()?).copied()
    }

    /// Those that another list doesn't have, or has fewer times. The copies of a name come together.
    fn beyond<'b>(&'b self, other: &'b Self) -> impl Iterator<Item = (i32, &'a str)> + 'b {
        let first = self.names.iter().filter(|(_, copy)| *copy == 0);
        first.flat_map(|(name, _)| {
            let known = other.indices.get(name).map_or(0, Vec::len);
            self.indices[name].iter().skip(known).map(|index| (*index as i32, *name))
        })
    }

    /// The name with a number, and which copy it is when there are more. The number itself when it stands for nothing.
    fn text(&self, index: i32) -> String {
        match self.get(index) {
            Some((name, copy)) if self.indices[name].len() > 1 => format!("{name} [{}]", copy + 1),
            Some((name, _)) => name.to_owned(),
            None => index.to_string(),
        }
    }
}

/// The class and the name of an object, and which of those with the same two it is.
type Key<'a> = (&'static str, &'a str, usize);

/// What C# has a reference to.
enum Seen<'a> {
    Nothing,
    Object(Place, &'a Record),
    List(Place, &'a Items),
}

/// One of the two files.
struct Side<'a> {
    behavior: Behavior<'a>,
    events: Copies<'a>,
    variables: Copies<'a>,
    properties: Copies<'a>,
    /// Those of [`VARIABLE_LISTS`].
    variable_lists: [Option<Place>; 3],
    /// The objects that are compared by themselves.
    named: Vec<(&'a Place, Key<'a>)>,
    keys: HashMap<&'a Place, Key<'a>>,
}

impl<'a> Side<'a> {
    fn new(behavior: &Behavior<'a>) -> Self {
        let mut counts: HashMap<(&str, &str), usize> = HashMap::new();
        let named = behavior.symbols.objects().iter().filter_map(|place| {
            let record = behavior.record(place)?;
            let class = &*class_of(record.ty()).name;
            let name = record.str("name").ok().flatten().filter(|_| !NOT_NAMED.contains(&class))?;
            let count = counts.entry((class, name)).or_default();
            *count += 1;
            Some((place, (class, name, *count - 1)))
        });
        let named: Vec<_> = named.collect();
        let document = behavior.document;
        let data = behavior.symbols.graph_data.as_ref();
        let values = data.and_then(|data| data.target_in(document, "variableInitialValues"));
        Self {
            behavior: *behavior,
            events: Copies::new(behavior, IndexRole::Event),
            variables: Copies::new(behavior, IndexRole::Variable),
            properties: Copies::new(behavior, IndexRole::CharacterProperty),
            variable_lists: [
                data.and_then(|data| data.field(document, "variableInfos")),
                data.and_then(|data| data.field(document, "variableBounds")),
                values.and_then(|values| values.field(document, "wordVariableValues")),
            ],
            keys: named.iter().copied().collect(),
            named,
        }
    }

    /// The names that numbers with a role stand for. `None` for those that are compared as they are.
    fn names(&self, role: IndexRole) -> Option<&Copies<'a>> {
        match role {
            IndexRole::Event => Some(&self.events),
            IndexRole::Variable => Some(&self.variables),
            IndexRole::CharacterProperty => Some(&self.properties),
            IndexRole::State | IndexRole::Animation => None,
        }
    }

    fn see(&self, place: Place) -> Seen<'a> {
        let document: &'a HavokDocument = self.behavior.document;
        if let Some(items) = place.items(document) {
            return Seen::List(place, items);
        }
        let target = place.target(document).and_then(|target| Some((target.record(document)?, target)));
        target.map_or(Seen::Nothing, |(record, place)| Seen::Object(place, record))
    }

    fn variable(&self, list: usize, index: usize) -> Seen<'a> {
        self.variable_lists[list].as_ref().map_or(Seen::Nothing, |list| self.see(list.item(index)))
    }

    fn describe(&self, seen: &Seen) -> FieldText {
        match seen {
            Seen::Nothing => FieldText::Nothing,
            Seen::List(_, items) => FieldText::Entries(items.len()),
            Seen::Object(place, record) => FieldText::Text(match self.keys.get(place) {
                Some((class, name, _)) => format!("{class} {name}"),
                None => class_of(record.ty()).name.to_string(),
            }),
        }
    }
}

/// A field of a class.
struct Field {
    step: Step,
    /// Its index in [`Record::fields`].
    position: usize,
    name: String,
    role: Option<IndexRole>,
}

/// The differences found below one object or variable.
#[derive(Default)]
struct Fields {
    /// The way to where it is.
    path: String,
    changes: Vec<FieldChange>,
    /// The objects that were compared.
    visited: HashSet<ObjectId>,
}

struct Diff<'a> {
    ours: &'a Side<'a>,
    theirs: &'a Side<'a>,
    meta: &'a HavokMeta,
    /// By the address of the class.
    fields_of: HashMap<usize, Arc<[Field]>>,
    found: Fields,
}

impl Diff<'_> {
    fn compare_events(&self, changes: &mut Vec<BehaviorChange>) {
        let (ours, theirs) = (&self.ours.events, &self.theirs.events);
        let mut add = |index, status, name: &str| {
            let (name, fields) = (name.to_owned(), Vec::new());
            changes.push(BehaviorChange { subject: Subject::Event(index), status, class: "event", name, fields });
        };
        ours.beyond(theirs).for_each(|(index, name)| add(Some(index), ChangeStatus::Added, name));
        theirs.beyond(ours).for_each(|(_, name)| add(None, ChangeStatus::Removed, name));
    }

    fn compare_variables(&mut self, changes: &mut Vec<BehaviorChange>) {
        let (ours, theirs) = (self.ours, self.theirs);
        let mut add = |index, status, name: &str, fields| {
            let (subject, name) = (Subject::Variable(index), name.to_owned());
            changes.push(BehaviorChange { subject, status, class: "variable", name, fields });
        };
        for (index, (name, copy)) in ours.variables.names.iter().enumerate() {
            let number = Some(index as i32);
            // C# compares each copy of a name with the game's first, so that files with two `MoveType` are never unchanged
            let twin = theirs.variables.indices.get(name).and_then(|indices| indices.get(*copy));
            let Some(twin) = twin else {
                add(number, ChangeStatus::Added, name, Vec::new());
                continue;
            };
            for (list, label) in VARIABLE_LISTS.into_iter().enumerate() {
                self.found.path = label.to_owned();
                self.compare(ours.variable(list, index), theirs.variable(list, *twin), 0);
            }
            let fields = self.take();
            if !fields.is_empty() {
                add(number, ChangeStatus::Modified, name, fields);
            }
        }
        theirs.variables.beyond(&ours.variables).for_each(|(_, name)| {
            add(None, ChangeStatus::Removed, name, Vec::new());
        });
    }

    fn compare_objects(&mut self, changes: &mut Vec<BehaviorChange>) {
        let (ours, theirs) = (self.ours, self.theirs);
        let mut add = |place: Option<&Place>, status, (class, name, _): &Key, fields| {
            let (subject, name) = (Subject::Object(place.cloned()), (*name).to_owned());
            changes.push(BehaviorChange { subject, status, class, name, fields });
        };
        let mut twins: HashMap<&Key, &Place> = theirs.named.iter().map(|(place, key)| (key, *place)).collect();
        for (place, key) in &ours.named {
            let Some(twin) = twins.remove(key) else {
                add(Some(place), ChangeStatus::Added, key, Vec::new());
                continue;
            };
            self.compare_records(place, twin, 0);
            let fields = self.take();
            if !fields.is_empty() {
                add(Some(place), ChangeStatus::Modified, key, fields);
            }
        }
        for (_, key) in theirs.named.iter().filter(|(_, key)| twins.contains_key(key)) {
            add(None, ChangeStatus::Removed, key, Vec::new());
        }
    }

    fn take(&mut self) -> Vec<FieldChange> {
        std::mem::take(&mut self.found).changes
    }

    fn fields_of(&mut self, ty: Type<'static>) -> Arc<[Field]> {
        // The registries are never dropped, so an address is always the same type
        let fields = self.fields_of.entry(std::ptr::from_ref(ty.data()) as usize).or_insert_with(|| {
            let roles = self.meta.index_fields(self.ours.behavior.document.profile.sdk, ty);
            let class = class_of(ty);
            let field = |index: &usize| Field {
                step: Step::Field(*index as u16),
                position: ty.fields()[..*index].iter().filter(|field| field.is_serialized()).count(),
                name: class.field_name(*index),
                role: roles.iter().find(|(field, _)| field == index).map(|(_, role)| *role),
            };
            class.fields.iter().map(field).collect()
        });
        fields.clone()
    }

    /// Compares the fields of two objects or records that go together.
    fn compare_records(&mut self, place: &Place, twin: &Place, depth: usize) {
        let (Some(record), Some(other)) = (self.ours.behavior.record(place), self.theirs.behavior.record(twin)) else {
            return;
        };
        // Each game has classes of its own, whose fields don't go together
        if !std::ptr::eq(record.ty().data(), other.ty().data()) {
            return;
        }
        if depth > MAX_DEPTH || place.as_object().is_some_and(|object| !self.found.visited.insert(object)) {
            return;
        }
        let others = other.fields().map(|(_, value)| value);
        let values: Vec<_> = record.fields().map(|(_, value)| value).zip(others).collect();
        for field in &*self.fields_of(record.ty()) {
            let (value, other) = values[field.position];
            let at = self.found.path.len();
            let dot = if at == 0 { "" } else { "." };
            self.found.path.extend([dot, &field.name]);
            if !is_scalar(value) {
                let other = self.theirs.see(twin.then(field.step));
                self.compare(self.ours.see(place.then(field.step)), other, depth + 1);
            } else if let Some(role) = field.role.map(|role| self.ours.behavior.role_in(place, role)) {
                self.compare_numbers(role, &place.then(field.step), value, other);
            } else if !same_value(value, other) {
                self.add_values(&place.then(field.step), value, other, true);
            }
            self.found.path.truncate(at);
        }
    }

    /// Compares what two fields or elements hold or lead to: objects with a name by that, others with all that they have.
    fn compare(&mut self, seen: Seen, other: Seen, depth: usize) {
        match (&seen, &other) {
            (Seen::Nothing, Seen::Nothing) => {}
            (Seen::List(place, items), Seen::List(twin, others)) => {
                let same_length = items.len() == others.len();
                if !same_length {
                    self.add_structure(&seen, &other);
                }
                for index in 0..items.len().min(others.len()) {
                    let at = self.found.path.len();
                    // Writing to a string can't fail
                    let _ = write!(self.found.path, "[{index}]");
                    match (scalar_at(items, index), scalar_at(others, index)) {
                        (Some(value), Some(other)) if same_value(&value, &other) => {}
                        (Some(value), Some(other)) => self.add_values(&place.item(index), &value, &other, same_length),
                        _ => {
                            let other = self.theirs.see(twin.item(index));
                            self.compare(self.ours.see(place.item(index)), other, depth);
                        }
                    }
                    self.found.path.truncate(at);
                }
            }
            (Seen::Object(place, record), Seen::Object(twin, other_record)) if record.ty() == other_record.ty() => {
                match (self.ours.keys.get(place), self.theirs.keys.get(twin)) {
                    (None, None) if NOT_NAMED.contains(&&*record.ty().identity) => {}
                    (None, None) => self.compare_records(place, twin, depth),
                    (key, other_key) if key == other_key => {}
                    _ => self.add_structure(&seen, &other),
                }
            }
            _ => self.add_structure(&seen, &other),
        }
    }

    /// Compares two numbers of events, variables or others with names.
    fn compare_numbers(&mut self, role: IndexRole, place: &Place, value: &Value, other: &Value) {
        let (Some(names), Some(other_names)) = (self.ours.names(role), self.theirs.names(role)) else {
            if !same_value(value, other) {
                self.add_values(place, value, other, true);
            }
            return;
        };
        let (index, other_index) = (number(value), number(other));
        let wanted = other_names.get(other_index);
        if names.get(index) == wanted {
            return;
        }
        let target = match wanted {
            Some((name, copy)) => self.ours.behavior.names(role).and_then(|names| names.index_of(name, copy)),
            None => Some(-1).filter(|none| other_index == *none),
        };
        let target = target.and_then(|index| match value {
            Value::UInt(_) => u64::try_from(index).ok().map(Value::from),
            _ => Some(Value::from(index)),
        });
        let revert = target.map_or(Revert::Missing, |value| Revert::To(place.clone(), value));
        self.add(FieldText::Text(other_names.text(other_index)), FieldText::Text(names.text(index)), revert);
    }

    fn add_values(&mut self, place: &Place, value: &Value, other: &Value, can_revert: bool) {
        let ty = place.ty(self.ours.behavior.document);
        let text = |value| ty.and_then(|ty| value_text(ty, value)).map_or(FieldText::Nothing, FieldText::Text);
        let revert = if can_revert { Revert::To(place.clone(), other.clone()) } else { Revert::Structure };
        self.add(text(other), text(value), revert);
    }

    fn add_structure(&mut self, seen: &Seen, other: &Seen) {
        self.add(self.theirs.describe(other), self.ours.describe(seen), Revert::Structure);
    }

    fn add(&mut self, old: FieldText, new: FieldText, revert: Revert) {
        self.found.changes.push(FieldChange { path: self.found.path.clone(), old, new, revert });
    }
}

/// Whether it is a value and not an object, a record or a list. A text that is null is one.
fn is_scalar(value: &Value) -> bool {
    !matches!(
        value,
        Value::Pointer(_)
            | Value::PointedValues(_)
            | Value::Record(_)
            | Value::Array(_)
            | Value::PropertyBag
            | Value::Unserialized(_)
    )
}

fn scalar_at(items: &Items, index: usize) -> Option<Value> {
    match items {
        Items::Records(_) => None,
        _ => item(items, index).filter(is_scalar),
    }
}

/// -1 for one that doesn't fit.
fn number(value: &Value) -> i32 {
    let number = match value {
        Value::Int(value) => i32::try_from(*value).ok(),
        Value::UInt(value) => i32::try_from(*value).ok(),
        _ => None,
    };
    number.unwrap_or(-1)
}
