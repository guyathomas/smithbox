use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::VanillaStatus;
use sb_havok::{HavokDocument, Items, ObjectId, Record, Value};

use super::classes::{class_of, Link};
use super::place::{item, Found, Place, Step};

/// The fields of a Havok file against those of the game's copy of it (`HavokFieldCompare.cs`).
///
/// The two are paired by going through them together from the root: the same field of paired objects, and the same index of
/// paired lists. An object without a pair is `Added`. A value is `Modified` when it differs from its pair, and an object, list
/// or record when anything below it does. That a pointer leads to another object doesn't count while that object is the same as
/// its own pair, as in C#. Lists of lists are compared as well, where C# calls each of them `Modified` as soon as it has
/// elements.
///
/// Made for one state of a document, which it doesn't keep: [`HavokDoc::changes`](super::HavokDoc::changes) says when it has
/// to be made again.
#[derive(Debug)]
pub struct Comparison {
    /// `None` when the game doesn't have the file.
    vanilla: Option<Arc<HavokDocument>>,
    pairs: HashMap<ObjectId, ObjectId>,
    /// By object, whether it or anything below it differs. Only for those with a pair.
    modified: Vec<bool>,
}

/// An object or a record in one, with its pair.
type Pair<'a> = (Option<ObjectId>, &'a Record, Option<ObjectId>, &'a Record);

impl Comparison {
    pub fn new(ours: &HavokDocument, vanilla: Option<Arc<HavokDocument>>) -> Self {
        let mut comparison = Self { vanilla, pairs: HashMap::new(), modified: Vec::new() };
        // C# has other classes for each SDK, so nothing pairs up
        if let Some(vanilla) = comparison.vanilla.clone().filter(|vanilla| vanilla.profile.sdk == ours.profile.sdk) {
            comparison.pairs = pair(ours, &vanilla);
            comparison.modified = comparison.find_modified(ours, &vanilla);
        }
        comparison
    }

    /// The object of the game's file that an object is compared with.
    pub fn pair(&self, object: ObjectId) -> Option<ObjectId> {
        self.pairs.get(&object).copied()
    }

    /// A field, an element, a record or an object of the document that this was made for. What a pointer leads to counts for
    /// it, so an added object makes the pointer `Modified`.
    pub fn status(&self, document: &HavokDocument, place: &Place) -> VanillaStatus {
        let Some(vanilla) = &self.vanilla else { return VanillaStatus::Added };
        let Some(pair) = self.pair(place.object) else { return VanillaStatus::Added };
        if place.steps().is_empty() {
            return self.changed_if(self.modified[place.object.0 as usize]);
        }
        let Some(ours) = place.find(document) else { return VanillaStatus::None };
        let theirs = self.their_place(document, place, vanilla, pair);
        match theirs.as_ref().and_then(|theirs| theirs.find(&**vanilla)) {
            Some(theirs) => self.changed_if(self.found_differ(ours, theirs)),
            None if matches!(place.steps().last(), Some(Step::Item(_))) => VanillaStatus::Added,
            // An element of a list that is behind the end of the game's
            None if place.steps().iter().any(|step| matches!(step, Step::Item(_))) => VanillaStatus::Added,
            None => VanillaStatus::Modified,
        }
    }

    /// Where the pair of a place of the document is, if it has as many elements in its lists.
    fn their_place(
        &self,
        ours: &HavokDocument,
        place: &Place,
        theirs: &HavokDocument,
        pair: ObjectId,
    ) -> Option<Place> {
        match std::ptr::eq(ours.objects[place.object].ty().data(), theirs.objects[pair].ty().data()) {
            true => Some(Place { object: pair, steps: place.steps.clone() }),
            // The classes of two games of one SDK
            false => place.path(ours).and_then(|path| Place::parse(theirs, pair, &path)),
        }
    }

    /// What the game's file has at a place of the document that this was made for. Pointers in it lead to objects of the game's
    /// file.
    pub fn original(&self, document: &HavokDocument, place: &Place) -> Option<Value> {
        let vanilla = self.vanilla.as_deref()?;
        let pair = self.pair(place.object).filter(|_| !place.steps().is_empty())?;
        self.their_place(document, place, vanilla, pair)?.value(vanilla)
    }

    fn changed_if(&self, is_changed: bool) -> VanillaStatus {
        if is_changed {
            VanillaStatus::Modified
        } else {
            VanillaStatus::Unchanged
        }
    }

    fn find_modified(&self, ours: &HavokDocument, vanilla: &HavokDocument) -> Vec<bool> {
        let mut modified = vec![false; ours.objects.len()];
        // Which objects lead to an object
        let mut from: HashMap<ObjectId, Vec<ObjectId>> = HashMap::new();
        let mut open = Vec::new();
        for (object, pair) in &self.pairs {
            let (a, b) = (&ours.objects[*object], &vanilla.objects[*pair]);
            if self.records_differ(a, b, &mut |target| from.entry(target).or_default().push(*object)) {
                modified[object.0 as usize] = true;
                open.push(*object);
            }
        }
        while let Some(object) = open.pop() {
            for owner in from.remove(&object).into_iter().flatten() {
                if !std::mem::replace(&mut modified[owner.0 as usize], true) {
                    open.push(owner);
                }
            }
        }
        modified
    }

    fn found_differ(&self, ours: Found, theirs: Found) -> bool {
        if let (Some(ours), Some(theirs)) = (ours.record(), theirs.record()) {
            return self.records_differ(ours, theirs, &mut |_| {});
        }
        match (ours.value(), theirs.value()) {
            (Some(ours), Some(theirs)) => self.differs(&ours, &theirs, &mut |_| {}),
            _ => true,
        }
    }

    fn records_differ(&self, ours: &Record, theirs: &Record, leads_to: &mut impl FnMut(ObjectId)) -> bool {
        let same_class = std::ptr::eq(ours.ty().data(), theirs.ty().data());
        let mut others = theirs.fields();
        let mut differs = false;
        for (name, value) in ours.fields() {
            let other = if same_class { others.next().map(|(_, value)| value) } else { theirs.get(name) };
            // All of them, for the objects that they lead to
            differs |= other.is_none_or(|other| self.differs(value, other, leads_to));
        }
        differs
    }

    /// Whether a value differs from its pair. The objects that it leads to are given to `leads_to`, and count when it is known
    /// that they do.
    fn differs(&self, ours: &Value, theirs: &Value, leads_to: &mut impl FnMut(ObjectId)) -> bool {
        match (ours, theirs) {
            (Value::Pointer(Some(ours)), Value::Pointer(Some(_))) => {
                leads_to(*ours);
                !self.pairs.contains_key(ours) || self.modified.get(ours.0 as usize).is_some_and(|modified| *modified)
            }
            (Value::Record(ours), Value::Record(theirs)) => self.records_differ(ours, theirs, leads_to),
            (Value::Array(ours), Value::Array(theirs)) => self.items_differ(&ours.items, &theirs.items, leads_to),
            _ => !same_value(ours, theirs),
        }
    }

    fn items_differ(&self, ours: &Items, theirs: &Items, leads_to: &mut impl FnMut(ObjectId)) -> bool {
        if ours.len() != theirs.len() {
            // Not `leads_to`: what is in them doesn't matter any more
            return true;
        }
        match (ours, theirs) {
            (Items::Records(ours), Items::Records(theirs)) => {
                let pairs = ours.iter().zip(theirs);
                pairs.fold(false, |differs, (a, b)| self.records_differ(a, b, leads_to) || differs)
            }
            (Items::Values(ours), Items::Values(theirs)) => {
                let pairs = ours.iter().zip(theirs);
                pairs.fold(false, |differs, (a, b)| self.differs(a, b, leads_to) || differs)
            }
            (Items::F32(ours), Items::F32(theirs)) => !ours.iter().zip(theirs).all(|(a, b)| same_float(*a, *b)),
            (Items::Vector4(_), Items::Vector4(_)) => (0..ours.len()).any(|index| {
                let (Some(a), Some(b)) = (item(ours, index), item(theirs, index)) else { return true };
                !same_value(&a, &b)
            }),
            _ => ours != theirs,
        }
    }
}

/// As `Equals` of .NET: NaN is equal to itself, and 0 to -0.
fn same_float(a: f32, b: f32) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

pub(crate) fn same_value(a: &Value, b: &Value) -> bool {
    let vectors = |a: &[sb_io::Vector4], b: &[sb_io::Vector4]| {
        let parts = |v: &sb_io::Vector4| [v.x, v.y, v.z, v.w];
        a.iter().flat_map(parts).zip(b.iter().flat_map(parts)).all(|(a, b)| same_float(a, b))
    };
    match (a, b) {
        (Value::Float(a), Value::Float(b)) => same_float(*a, *b),
        (Value::Double(a), Value::Double(b)) => a == b || (a.is_nan() && b.is_nan()),
        (Value::Vector4(a), Value::Vector4(b)) => vectors(&[*a], &[*b]),
        (Value::Quaternion(a), Value::Quaternion(b)) => {
            [(a.x, b.x), (a.y, b.y), (a.z, b.z), (a.w, b.w)].iter().all(|(a, b)| same_float(*a, *b))
        }
        (Value::Matrix3(a), Value::Matrix3(b)) => vectors(&**a, &**b),
        (Value::Matrix4(a), Value::Matrix4(b)) => vectors(&**a, &**b),
        _ => a == b,
    }
}

/// Pairs the objects. One that several values lead to is paired by the one that is reached first, which with a stack is the
/// last field.
fn pair(ours: &HavokDocument, vanilla: &HavokDocument) -> HashMap<ObjectId, ObjectId> {
    let mut pairs = HashMap::new();
    let mut stack: Vec<Pair> = vec![(Some(ours.root), ours.root(), Some(vanilla.root), vanilla.root())];
    while let Some((id, a, other, b)) = stack.pop() {
        if a.ty() != b.ty() {
            continue;
        }
        if let (Some(id), Some(other)) = (id, other) {
            if pairs.contains_key(&id) {
                continue;
            }
            pairs.insert(id, other);
        }
        let links = &class_of(a.ty()).links;
        if links.is_empty() {
            continue;
        }
        let same_class = std::ptr::eq(a.ty().data(), b.ty().data());
        let (values, others): (Vec<_>, Vec<_>) = (a.fields().collect(), b.fields().collect());
        for Link { position, .. } in links {
            let (name, value) = values[usize::from(*position)];
            let other = if same_class { Some(others[usize::from(*position)].1) } else { b.get(name) };
            let Some(other) = other else { continue };
            match (value, other) {
                (Value::Array(a), Value::Array(b)) => push_items(&mut stack, ours, vanilla, &a.items, &b.items),
                _ => push(&mut stack, ours, vanilla, value, other),
            }
        }
    }
    pairs
}

fn push<'a>(
    stack: &mut Vec<Pair<'a>>,
    ours: &'a HavokDocument,
    vanilla: &'a HavokDocument,
    a: &'a Value,
    b: &'a Value,
) {
    match (a, b) {
        (Value::Pointer(Some(a)), Value::Pointer(Some(b))) => {
            if let (Some(x), Some(y)) = (ours.objects.get(*a), vanilla.objects.get(*b)) {
                stack.push((Some(*a), x, Some(*b), y));
            }
        }
        (Value::Record(a), Value::Record(b)) => stack.push((None, a, None, b)),
        _ => {}
    }
}

/// Lists in lists aren't looked into, as in C#.
fn push_items<'a>(
    stack: &mut Vec<Pair<'a>>,
    ours: &'a HavokDocument,
    vanilla: &'a HavokDocument,
    a: &'a Items,
    b: &'a Items,
) {
    match (a, b) {
        (Items::Records(a), Items::Records(b)) => {
            // Those that lead to no object have no pairs to find
            if a.first().is_some_and(|record| !class_of(record.ty()).links.is_empty()) {
                stack.extend(a.iter().zip(b).map(|(a, b)| (None, a, None, b)));
            }
        }
        (Items::Values(a), Items::Values(b)) => a.iter().zip(b).for_each(|(a, b)| push(stack, ours, vanilla, a, b)),
        _ => {}
    }
}
