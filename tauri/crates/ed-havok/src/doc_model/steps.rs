use std::cmp::Ordering;
use std::collections::HashMap;

use sb_contract::{AppError, Result};
use sb_havok::reflection::Type;
use sb_havok::{ObjectGraph, ObjectId, Record, Value};

use super::change::{gone, insert, remove, set, Change, ObjectsMut};
use super::place::{Objects, Place, Step};

/// Something that isn't in the document at the moment.
#[derive(Debug, Clone)]
pub struct Taken {
    pub(super) ty: Type<'static>,
    pub(super) value: Value,
}

/// Where a value is, whatever steps do to the lists around it. A step of C# has references to records and lists instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Slot {
    owner: Owner,
    part: Part,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Owner {
    Object(ObjectId),
    /// By its index in [`Parts::inner`].
    Inner(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    Field(u16),
    /// By its number, see [`Inner::elements`].
    Element(usize),
}

/// A record or list in a slot. Of those that were in the same slot one is in the document, and the others are out.
#[derive(Debug, Clone)]
struct Inner {
    slot: Slot,
    out: Option<ObjectId>,
    /// All elements that the list has and had, in their order. Empty as long as none was added or removed: then the number of
    /// an element is its index. It keeps that number later.
    elements: Vec<Element>,
}

#[derive(Debug, Clone, Copy)]
struct Element {
    number: usize,
    /// How many steps keep it out of the list: those that removed it, and that which added it when that is undone.
    hidden: u32,
    out: Option<ObjectId>,
}

/// The values of a document that steps changed, and what they took out of it.
///
/// The steps of one history are undone in order, but each view of an editor has its own, and another view can have changed the
/// same lists in the meantime. So a step doesn't go by the place that a value had, but by its [`Slot`]. An element that is
/// removed keeps its position among the others for when it comes back. Which elements a list has depends only on the steps
/// that are done, not on the order in which they were done and undone.
#[derive(Debug, Clone, Default)]
pub(super) struct Parts {
    inner: Vec<Inner>,
    /// Which one is in a slot now, for those that a step had to do with.
    at: HashMap<Slot, usize>,
    /// Kept as long as the document is open, because steps of any history can still change what is in it.
    taken: HashMap<ObjectId, Taken>,
    ids: u32,
    /// All that was moved or replaced so far, for [`follow`](Self::follow).
    log: Vec<Move>,
}

/// What a change does to the places in a document. What was out before, or is afterwards, has an id.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Move {
    /// The element or the field.
    at: Place,
    kind: Kind,
    enters: Option<ObjectId>,
    leaves: Option<ObjectId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Added,
    Removed,
    Replaced,
}

impl Move {
    /// Where a place is after the move.
    fn carry(&self, place: &mut Place) {
        let Self { at, kind, enters, leaves } = self;
        if *enters == Some(place.object) {
            place.object = at.object;
            place.steps.splice(0..0, at.steps.iter().copied());
            return;
        }
        let depth = at.steps.len();
        if place.object != at.object || place.steps.len() < depth {
            return;
        }
        let leave = |place: &mut Place| {
            if let Some(id) = leaves {
                place.object = *id;
                place.steps.drain(..depth);
            }
        };
        if *kind == Kind::Replaced {
            // The field itself stays where it is
            if place.steps.len() > depth && place.steps.starts_with(&at.steps) {
                leave(place);
            }
            return;
        }
        let Some((Step::Item(moved), list)) = at.steps.split_last() else { return };
        if !place.steps.starts_with(list) {
            return;
        }
        let Some(Step::Item(item)) = place.steps.get_mut(depth - 1) else { return };
        match (kind, (*item).cmp(moved)) {
            (_, Ordering::Less) => {}
            (Kind::Added, _) => *item += 1,
            (_, Ordering::Greater) => *item -= 1,
            (_, Ordering::Equal) => leave(place),
        }
    }
}

impl Parts {
    /// The id is at the far end of those that objects have, so that a [`Place`] can lead into what is out.
    fn put_away(&mut self, ty: Type<'static>, value: Value) -> ObjectId {
        let id = ObjectId(u32::MAX - self.ids);
        self.ids += 1;
        self.taken.insert(id, Taken { ty, value });
        id
    }

    /// The point that the document is at now.
    pub fn moment(&self) -> usize {
        self.log.len()
    }

    /// Where a place is now that was right at a point.
    pub fn follow(&self, place: &Place, moment: usize) -> Place {
        let mut place = place.clone();
        self.log[moment..].iter().for_each(|step| step.carry(&mut place));
        place
    }

    fn note(&mut self, kind: Kind, at: Place, enters: Option<ObjectId>, leaves: Option<ObjectId>) {
        let step = Move { at, kind, enters, leaves };
        self.log.push(step);
    }

    fn slot(&mut self, place: &Place) -> Result<Slot> {
        let mut owner = Owner::Object(place.object);
        let mut slot = None;
        for step in &place.steps {
            if let Some(outer) = slot {
                owner = Owner::Inner(self.inner_at(outer));
            }
            let part = match (step, owner) {
                (Step::Field(field), _) => Part::Field(*field),
                (Step::Item(index), Owner::Inner(list)) => {
                    Part::Element(self.inner[list].number(*index as usize).ok_or_else(gone)?)
                }
                _ => return Err(gone()),
            };
            slot = Some(Slot { owner, part });
        }
        slot.ok_or_else(|| AppError::internal("A whole object can't be set"))
    }

    /// The record or list that is in a slot now.
    fn inner_at(&mut self, slot: Slot) -> usize {
        *self.at.entry(slot).or_insert_with(|| {
            self.inner.push(Inner { slot, out: None, elements: Vec::new() });
            self.inner.len() - 1
        })
    }

    /// A list that had so many elements before the first of them was added or removed.
    fn list(&mut self, place: &Place, count: usize) -> Result<usize> {
        let slot = self.slot(place)?;
        let list = self.inner_at(slot);
        let elements = &mut self.inner[list].elements;
        if elements.is_empty() {
            elements.extend((0..count).map(|number| Element { number, hidden: 0, out: None }));
        }
        Ok(list)
    }

    fn place(&self, mut slot: Slot) -> Place {
        let mut steps = Vec::new();
        let object = loop {
            match (slot.part, slot.owner) {
                (Part::Field(field), _) => steps.push(Step::Field(field)),
                (Part::Element(number), Owner::Inner(list)) => {
                    let list = &self.inner[list];
                    let (position, index) = list.find(number).unwrap_or((number, number));
                    if let Some(id) = list.elements.get(position).and_then(|element| element.out) {
                        break id;
                    }
                    steps.push(Step::Item(index as u32));
                }
                (Part::Element(_), Owner::Object(id)) => break id,
            }
            match slot.owner {
                Owner::Object(id) => break id,
                Owner::Inner(inner) => match self.inner[inner].out {
                    Some(id) => break id,
                    None => slot = self.inner[inner].slot,
                },
            }
        };
        steps.reverse();
        Place { object, steps }
    }

    /// The place of a list or record.
    fn place_of(&self, inner: usize) -> Place {
        match self.inner[inner].out {
            Some(id) => Place::from(id),
            None => self.place(self.inner[inner].slot),
        }
    }

    /// Forgets objects that weren't added after all: others will have their ids.
    pub fn forget_from(&mut self, first: usize) {
        self.at.retain(|slot, _| !matches!(slot.owner, Owner::Object(id) if id.0 as usize >= first));
    }
}

impl Inner {
    /// Those that are in the list, with their positions in `elements`.
    fn there(&self) -> impl Iterator<Item = (usize, &Element)> {
        self.elements.iter().enumerate().filter(|(_, element)| element.out.is_none())
    }

    fn number(&self, index: usize) -> Option<usize> {
        match self.elements.is_empty() {
            true => Some(index),
            false => self.there().nth(index).map(|(_, element)| element.number),
        }
    }

    /// The position of an element in `elements`, and its index in the list, also of one that isn't there.
    fn find(&self, number: usize) -> Option<(usize, usize)> {
        let mut index = 0;
        for (position, element) in self.elements.iter().enumerate() {
            if element.number == number {
                return Some((position, index));
            }
            index += usize::from(element.out.is_none());
        }
        None
    }
}

/// The objects of a document with those that a step is about to add, and what is out.
pub(super) struct Target<'a> {
    pub graph: &'a mut ObjectGraph,
    pub new: &'a mut [Record],
    pub parts: &'a mut Parts,
}

impl Objects for Target<'_> {
    fn object(&self, id: ObjectId) -> Option<&Record> {
        match (id.0 as usize).checked_sub(self.graph.len()) {
            Some(index) => self.new.get(index),
            None => self.graph.get(id),
        }
    }

    fn taken(&self, id: ObjectId) -> Option<&Taken> {
        self.parts.taken.get(&id)
    }
}

impl ObjectsMut for Target<'_> {
    fn object_mut(&mut self, id: ObjectId) -> Option<&mut Record> {
        match (id.0 as usize).checked_sub(self.graph.len()) {
            Some(index) => self.new.get_mut(index),
            None => self.graph.get_mut(id),
        }
    }

    fn taken_mut(&mut self, id: ObjectId) -> Option<&mut Taken> {
        self.parts.taken.get_mut(&id)
    }
}

/// A change that can be done and undone. Lists and records are indexes in [`Parts::inner`], and elements are numbers.
#[derive(Debug, Clone)]
enum Op {
    /// A value that nothing can lead into. `other` is the one to set when this is undone, whatever another step sets until
    /// then. `found` was there before the step was done or undone the last time.
    Set {
        slot: Slot,
        value: Value,
        other: Value,
        found: Value,
    },
    /// Puts a record or list into its slot. The same goes for `other` and `found`.
    Replace {
        inner: usize,
        other: usize,
        found: usize,
    },
    Show {
        list: usize,
        element: usize,
    },
    Hide {
        list: usize,
        element: usize,
    },
}

impl Op {
    /// Makes a change for the first time, and gives what takes it back. After an error nothing has changed.
    fn first(change: &Change, target: &mut Target) -> Result<Self> {
        match change {
            Change::Set { at, value } => {
                let ty = at.ty(target).ok_or_else(gone)?;
                let old = set(target, at, value.clone())?;
                let parts = &mut *target.parts;
                let slot = parts.slot(at)?;
                if !matches!(value, Value::Record(_) | Value::Array(_)) {
                    return Ok(Self::Set { slot, value: old.clone(), other: value.clone(), found: old });
                }
                let before = parts.inner_at(slot);
                let out = parts.put_away(ty, old);
                parts.inner[before].out = Some(out);
                parts.note(Kind::Replaced, at.clone(), None, Some(out));
                parts.at.remove(&slot);
                Ok(Self::Replace { inner: before, other: parts.inner_at(slot), found: before })
            }
            Change::Insert { list, index, value } => {
                let count = list.items(target).ok_or_else(gone)?.len();
                insert(target, list, *index, value.clone())?;
                target.parts.note(Kind::Added, list.item(*index), None, None);
                let list = target.parts.list(list, count)?;
                let inner = &mut target.parts.inner[list];
                // Behind those that are out at the moment and were there before it
                let position = inner.there().nth(*index).map_or(inner.elements.len(), |(position, _)| position);
                let element = inner.elements.len();
                inner.elements.insert(position, Element { number: element, hidden: 0, out: None });
                Ok(Self::Hide { list, element })
            }
            Change::Remove { list, index } => {
                let items = list.items(target).filter(|items| *index < items.len()).ok_or_else(gone)?;
                let count = items.len();
                let list = target.parts.list(list, count)?;
                let element = target.parts.inner[list].number(*index).ok_or_else(gone)?;
                Self::Hide { list, element }.run(target, true)
            }
        }
    }

    /// Does it, and gives what takes it back. With `is_exact` it puts back what was there before the last time. Nothing else may
    /// have changed the document since then.
    fn run(self, target: &mut Target, is_exact: bool) -> Result<Self> {
        let lost = || AppError::internal("What a step should put back isn't there");
        match self {
            Self::Set { slot, value, other, found } => {
                let next = if is_exact { found } else { value.clone() };
                let found = set(target, &target.parts.place(slot), next)?;
                Ok(Self::Set { slot, value: other, other: value, found })
            }
            Self::Replace { inner: own, other, found } => {
                let inner = if is_exact { found } else { own };
                let slot = target.parts.inner[inner].slot;
                let found = target.parts.inner_at(slot);
                if let Some(id) = target.parts.inner[inner].out {
                    let Taken { ty, value } = target.parts.taken.get(&id).cloned().ok_or_else(lost)?;
                    let at = target.parts.place(slot);
                    let old = set(target, &at, value)?;
                    let parts = &mut *target.parts;
                    parts.taken.remove(&id);
                    parts.inner[inner].out = None;
                    // Another step can have put something else there than `other`
                    let out = parts.put_away(ty, old);
                    parts.inner[found].out = Some(out);
                    parts.at.insert(slot, inner);
                    parts.note(Kind::Replaced, at, Some(id), Some(out));
                }
                Ok(Self::Replace { inner: other, other: own, found })
            }
            Self::Show { list, element } => {
                let (position, index) = target.parts.inner[list].find(element).ok_or_else(lost)?;
                let Element { hidden, out, .. } = target.parts.inner[list].elements[position];
                if let (1, Some(id)) = (hidden, out) {
                    let value = target.parts.taken.get(&id).ok_or_else(lost)?.value.clone();
                    let place = target.parts.place_of(list);
                    insert(target, &place, index, value)?;
                    target.parts.taken.remove(&id);
                    target.parts.note(Kind::Added, place.item(index), Some(id), None);
                }
                let out = out.filter(|_| hidden > 1);
                target.parts.inner[list].elements[position] = Element { number: element, hidden: hidden - 1, out };
                Ok(Self::Hide { list, element })
            }
            Self::Hide { list, element } => {
                let (position, index) = target.parts.inner[list].find(element).ok_or_else(lost)?;
                let Element { hidden, mut out, .. } = target.parts.inner[list].elements[position];
                if hidden == 0 {
                    let place = target.parts.place_of(list);
                    let ty = place.item(index).ty(target).ok_or_else(lost)?;
                    let value = remove(target, &place, index)?;
                    let id = target.parts.put_away(ty, value);
                    target.parts.note(Kind::Removed, place.item(index), None, Some(id));
                    out = Some(id);
                }
                target.parts.inner[list].elements[position] = Element { number: element, hidden: hidden + 1, out };
                Ok(Self::Show { list, element })
            }
        }
    }

    /// Where it changes something.
    fn place(&self, parts: &Parts) -> Place {
        match self {
            Self::Set { slot, .. } => parts.place(*slot),
            Self::Replace { inner, .. } => parts.place(parts.inner[*inner].slot),
            Self::Show { list, .. } | Self::Hide { list, .. } => parts.place_of(*list),
        }
    }
}

/// What a step does to one document. Doing it turns it into what undoes it, and the other way round.
#[derive(Debug, Default)]
pub(super) struct Steps {
    ops: Vec<Op>,
}

impl Steps {
    /// Makes changes one after another. When one fails, those before it are taken back.
    pub fn first(changes: &[Change], target: &mut Target) -> Result<Self> {
        let steps = run(changes.iter(), Op::first, target);
        if steps.is_err() {
            target.parts.forget_from(target.graph.len());
        }
        steps
    }

    /// `is_exact` is for when nothing else has changed the document since the last time. Then it is as it was before that
    /// afterwards, also where another step had set a value that this one sets too.
    pub fn run(&mut self, target: &mut Target, is_exact: bool) -> Result<()> {
        *self = run(self.ops.iter().cloned(), |op, target| op.run(target, is_exact), target)?;
        Ok(())
    }

    /// The objects of the document that it changes. Not those that are out.
    pub fn objects<'a>(&'a self, graph: &'a ObjectGraph, parts: &'a Parts) -> impl Iterator<Item = ObjectId> + 'a {
        self.ops.iter().map(|op| op.place(parts).object).filter(|object| graph.get(*object).is_some())
    }
}

fn run<T>(
    ops: impl Iterator<Item = T>,
    each: impl Fn(T, &mut Target) -> Result<Op>,
    target: &mut Target,
) -> Result<Steps> {
    let mut back = Vec::with_capacity(ops.size_hint().0);
    for op in ops {
        match each(op, target) {
            Ok(op) => back.push(op),
            Err(error) => {
                back.into_iter().rev().try_for_each(|op: Op| op.run(target, true).map(drop))?;
                return Err(error);
            }
        }
    }
    back.reverse();
    Ok(Steps { ops: back })
}
