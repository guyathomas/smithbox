use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use sb_contract::{AppError, Result};
use sb_havok::reflection::Type;
use sb_havok::{ObjectGraph, ObjectId, Record, Value};

use super::change::{gone, insert, remove, set, Change, ObjectsMut};
use super::place::{Objects, Place, Step};

/// An element of a list, or a record or list in a field, that is put in or taken out. Both when it is replaced.
///
/// What is out has an id of its own, so that a [`Place`] can lead to something in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Move {
    /// The element or the field.
    pub at: Place,
    pub enters: Option<ObjectId>,
    pub leaves: Option<ObjectId>,
}

impl Move {
    fn reverse(&self) -> Self {
        Self { at: self.at.clone(), enters: self.leaves, leaves: self.enters }
    }

    /// Where a place is after the move.
    pub fn carry(&self, place: &mut Place) {
        carry(&self.at, self.enters, self.leaves, place);
    }

    /// Where a place was before it.
    fn carry_back(&self, place: &mut Place) {
        carry(&self.at, self.leaves, self.enters, place);
    }

    fn is_reverse_of(&self, other: &Self) -> bool {
        self.enters == other.leaves && self.leaves == other.enters && self.at == other.at
    }

    fn ids(&self) -> impl Iterator<Item = ObjectId> {
        [Some(self.at.object), self.enters, self.leaves].into_iter().flatten()
    }
}

fn carry(at: &Place, enters: Option<ObjectId>, leaves: Option<ObjectId>, place: &mut Place) {
    if enters == Some(place.object) {
        place.object = at.object;
        place.steps.splice(0..0, at.steps.iter().copied());
        return;
    }
    if place.object != at.object {
        return;
    }
    let depth = at.steps.len();
    if enters.is_some() && leaves.is_some() {
        // The field itself stays where it is
        if let Some(id) = leaves.filter(|_| place.steps.len() > depth && place.steps.starts_with(&at.steps)) {
            place.object = id;
            place.steps.drain(..depth);
        }
        return;
    }
    let Some((Step::Item(moved), list)) = at.steps.split_last() else { return };
    if !place.steps.starts_with(list) {
        return;
    }
    let Some(Step::Item(item)) = place.steps.get_mut(depth - 1) else { return };
    match (leaves, (*item).cmp(moved)) {
        (_, Ordering::Less) => {}
        (None, _) => *item += 1,
        (Some(_), Ordering::Greater) => *item -= 1,
        (Some(id), Ordering::Equal) => {
            place.object = id;
            place.steps.drain(..depth);
        }
    }
}

/// Something that isn't in the document at the moment.
#[derive(Debug, Clone)]
pub struct Taken {
    pub(super) ty: Type<'static>,
    pub(super) value: Value,
}

/// What steps moved in the lists of a document, and what they took out of it.
///
/// A step of C# has references to the records that it changes, which stay right whatever other steps do with the lists that
/// the records are in. Here a step has places, and those of one history are right, because its steps are undone in order.
/// But each view of an editor has a history of its own, and another view can have changed the same lists in the meantime.
/// [`Steps`] finds its places again with this.
#[derive(Debug, Clone, Default)]
pub(super) struct Moves {
    log: Vec<Move>,
    /// Kept as long as the document is open, because steps of any history can still change what is in it.
    taken: HashMap<ObjectId, Taken>,
    ids: u32,
}

impl Moves {
    /// An id for something that is or will be out. They are at the far end of those that objects have.
    fn id(&mut self) -> ObjectId {
        self.ids += 1;
        ObjectId(u32::MAX - self.ids)
    }

    fn take(&mut self, ty: Type<'static>, value: Value) -> ObjectId {
        let id = self.id();
        self.taken.insert(id, Taken { ty, value });
        id
    }

    /// Which of the records or lists that were ever put in the place of another is in a field now.
    fn inside(&self, field: &Place) -> Option<ObjectId> {
        let mut field = field.clone();
        for step in self.log.iter().rev() {
            match step.enters {
                Some(id) if step.leaves.is_some() && step.at == field => return Some(id),
                _ => step.carry_back(&mut field),
            }
        }
        None
    }

    /// The point that the document is at now.
    pub fn len(&self) -> usize {
        self.log.len()
    }

    /// Where a place is now that was right at a point.
    pub fn follow(&self, place: &Place, point: usize) -> Place {
        let mut place = place.clone();
        self.since(point).iter().for_each(|step| step.carry(&mut place));
        place
    }

    /// The moves since a point, without those that were taken back.
    fn since(&self, point: usize) -> Vec<&Move> {
        let mut moves: Vec<&Move> = Vec::new();
        for step in &self.log[point..] {
            match moves.last().is_some_and(|last| step.is_reverse_of(last)) {
                true => drop(moves.pop()),
                false => moves.push(step),
            }
        }
        moves
    }
}

/// The objects of a document with those that a step is about to add, and what is out.
pub(super) struct Target<'a> {
    pub graph: &'a mut ObjectGraph,
    pub new: &'a mut [Record],
    pub moves: &'a mut Moves,
}

impl Objects for Target<'_> {
    fn object(&self, id: ObjectId) -> Option<&Record> {
        match (id.0 as usize).checked_sub(self.graph.len()) {
            Some(index) => self.new.get(index),
            None => self.graph.get(id),
        }
    }

    fn taken(&self, id: ObjectId) -> Option<&Taken> {
        self.moves.taken.get(&id)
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
        self.moves.taken.get_mut(&id)
    }
}

/// A change that can be done and undone.
#[derive(Debug, Clone)]
enum Op {
    /// A value that nothing can lead into. `other` is the one to set when this is undone, whatever another step sets until then.
    Set {
        at: Place,
        value: Value,
        other: Value,
    },
    Move(Move),
    /// An element that should have been taken out, but another step had done that already.
    Skipped(Move),
}

impl Op {
    fn first(change: &Change, target: &mut Target) -> Result<Self> {
        match change {
            Change::Set { at, value } if matches!(value, Value::Record(_) | Value::Array(_)) => {
                let ty = at.ty(target).ok_or_else(gone)?;
                let enters = Some(target.moves.take(ty, value.clone()));
                let leaves = target.moves.inside(at).unwrap_or_else(|| target.moves.id());
                Self::Move(Move { at: at.clone(), enters, leaves: Some(leaves) }).run(target)
            }
            Change::Set { at, value } => {
                let other = set(target, at, value.clone())?;
                Ok(Self::Set { at: at.clone(), value: other, other: value.clone() })
            }
            Change::Insert { list, index, value } => {
                let ty = list.ty(target).and_then(Type::inherited_sub_type).ok_or_else(gone)?;
                let enters = Some(target.moves.take(ty, value.clone()));
                Self::Move(Move { at: list.item(*index), enters, leaves: None }).run(target)
            }
            Change::Remove { list, index } => {
                let leaves = Some(target.moves.id());
                Self::Move(Move { at: list.item(*index), enters: None, leaves }).run(target)
            }
        }
    }

    /// Does it, and gives what takes it back. After an error nothing has changed.
    fn run(self, target: &mut Target) -> Result<Self> {
        let lost = || AppError::internal("What a step should put back isn't there");
        let mut step = match self {
            Self::Set { at, value, other } => {
                set(target, &at, value.clone())?;
                return Ok(Self::Set { at, value: other, other: value });
            }
            Self::Skipped(step) => return Ok(Self::Move(step)),
            Self::Move(step) => step,
        };
        let back = step.reverse();
        match (step.enters, step.leaves) {
            (Some(enters), None) => {
                let (list, index) = split(&step.at)?;
                let taken = target.moves.taken.remove(&enters).ok_or_else(lost)?;
                insert(target, &list, index, taken.value)?;
            }
            (None, Some(_)) if step.at.steps.is_empty() => return Ok(Self::Skipped(step)),
            (None, Some(leaves)) => {
                let (list, index) = split(&step.at)?;
                let ty = step.at.ty(target).ok_or_else(lost)?;
                let value = remove(target, &list, index)?;
                target.moves.taken.insert(leaves, Taken { ty, value });
            }
            (Some(enters), Some(leaves)) => {
                // Another step can have put something else there
                let inside = target.moves.inside(&step.at).unwrap_or(leaves);
                if inside == enters {
                    return Ok(Self::Move(back));
                }
                let taken = target.moves.taken.remove(&enters).ok_or_else(lost)?;
                let value = set(target, &step.at, taken.value)?;
                target.moves.taken.insert(inside, Taken { ty: taken.ty, value });
                step.leaves = Some(inside);
            }
            (None, None) => return Ok(Self::Move(back)),
        }
        target.moves.log.push(step);
        Ok(Self::Move(back))
    }

    fn at(&mut self) -> &mut Place {
        match self {
            Self::Set { at, .. } | Self::Move(Move { at, .. }) | Self::Skipped(Move { at, .. }) => at,
        }
    }

    /// What it will move.
    fn as_move(&self) -> Option<&Move> {
        match self {
            // What is out already
            Self::Move(Move { at, enters: None, .. }) if at.steps.is_empty() => None,
            Self::Move(step) => Some(step),
            _ => None,
        }
    }
}

fn split(at: &Place) -> Result<(Place, usize)> {
    match at.split_last() {
        Some((list, Step::Item(index))) => Ok((list, index as usize)),
        _ => Err(AppError::internal("Only elements of lists can be added or removed")),
    }
}

/// What a step does to one document. Doing it turns it into what undoes it, and the other way round.
#[derive(Debug, Default)]
pub(super) struct Steps {
    ops: Vec<Op>,
    /// How many moves the document had when the places were right.
    at: usize,
}

impl Steps {
    /// Makes changes one after another. When one fails, those before it are taken back.
    pub fn first(changes: &[Change], target: &mut Target) -> Result<Self> {
        run(changes.iter(), Op::first, target)
    }

    pub fn run(&mut self, target: &mut Target) -> Result<()> {
        self.find_again(target.moves);
        *self = run(self.ops.iter().cloned(), Op::run, target)?;
        Ok(())
    }

    /// The objects of the document that it changes. Not those that are out.
    pub fn objects<'a>(&'a self, graph: &'a ObjectGraph) -> impl Iterator<Item = ObjectId> + 'a {
        let places = self.ops.iter().map(|op| match op {
            Op::Set { at, .. } | Op::Move(Move { at, .. }) | Op::Skipped(Move { at, .. }) => at.object,
        });
        places.filter(|object| graph.get(*object).is_some())
    }

    /// Finds the places again after other steps moved something.
    fn find_again(&mut self, moves: &Moves) {
        let others = moves.since(self.at);
        let touched: HashSet<_> = others.iter().flat_map(|step| step.ids()).collect();
        if !self.ops.iter_mut().any(|op| touched.contains(&op.at().object)) {
            return;
        }
        // Each place is right after the ops before it, so it goes back through them, then through the others' moves, and
        // through the ops again as they are now
        let before: Vec<_> = self.ops.iter().map(|op| op.as_move().cloned()).collect();
        let mut after: Vec<Move> = Vec::new();
        for (index, op) in self.ops.iter_mut().enumerate() {
            let find = |place: &Place| {
                let mut place = place.clone();
                before[..index].iter().rev().flatten().for_each(|step| step.carry_back(&mut place));
                others.iter().for_each(|step| step.carry(&mut place));
                after.iter().for_each(|step| step.carry(&mut place));
                place
            };
            let enters = matches!(op, Op::Move(Move { enters: Some(_), leaves: None, .. }));
            *op.at() = match op.at().split_last() {
                Some((list, Step::Item(index))) if enters => {
                    // Behind the next element before it that is still there
                    let element = (0..index).rev().map(|index| find(&list.item(index as usize)));
                    let last = element.filter_map(|place| place.split_last()).next();
                    match last {
                        Some((list, Step::Item(index))) => list.item(index as usize + 1),
                        _ => find(&list).item(0),
                    }
                }
                _ => find(op.at()),
            };
            after.extend(op.as_move().cloned());
        }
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
                back.into_iter().rev().try_for_each(|op: Op| op.run(target).map(drop))?;
                return Err(error);
            }
        }
    }
    back.reverse();
    Ok(Steps { ops: back, at: target.moves.log.len() })
}
