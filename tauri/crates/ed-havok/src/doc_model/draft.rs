use std::collections::HashMap;

use sb_contract::{AppError, Result};
use sb_havok::{HavokDocument, Items, ObjectId, Record, Value};

use super::change::{gone, insert, pointers, record_mut, remove, set, Change, Edits, ObjectsMut};
use super::place::{Objects, Place, Step};

/// An edit of one document that is being made.
///
/// It works as the C# code does, which first makes a list of actions and then does them in order:
///
/// - Reading a document gives its values as they are before the edit, whatever the draft holds already.
/// - An object that the draft [adds](Self::add) can be read and changed right away, because nothing refers to it yet.
/// - A [`Place`] in the document names what was there before the edit. When the draft adds or removes elements before
///   it in a list, the place still means the same one, like a C# reference. For new objects it is the place now.
/// - The index to insert at or to remove is that at that point of the edit. [`len`](Self::len) helps to add at the end.
pub struct Draft<'a> {
    document: &'a HavokDocument,
    first: u32,
    new: Vec<Record>,
    changes: Vec<Change>,
    /// The changes that move or replace what is in lists and records, by object.
    shifts: HashMap<ObjectId, Vec<usize>>,
    /// The number of elements of the lists that were changed.
    lens: HashMap<Place, usize>,
}

impl Objects for Draft<'_> {
    fn object(&self, id: ObjectId) -> Option<&Record> {
        match id.0.checked_sub(self.first) {
            Some(index) => self.new.get(index as usize),
            None => self.document.objects.get(id),
        }
    }
}

impl ObjectsMut for Draft<'_> {
    fn object_mut(&mut self, id: ObjectId) -> Option<&mut Record> {
        self.new.get_mut(id.0.checked_sub(self.first)? as usize)
    }
}

impl<'a> Draft<'a> {
    pub fn new(document: &'a HavokDocument) -> Self {
        Self {
            document,
            first: document.objects.len() as u32,
            new: Vec::new(),
            changes: Vec::new(),
            shifts: HashMap::new(),
            lens: HashMap::new(),
        }
    }

    /// The document as it is before the edit.
    pub fn document(&self) -> &'a HavokDocument {
        self.document
    }

    /// Whether the draft does nothing yet.
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// A record with default values, to fill and then put into a list or [add](Self::add).
    pub fn record(&self, identity: &str) -> Result<Record> {
        Ok(self.document.objects.new_record(identity)?)
    }

    /// Adds an object. It is part of the file once a value of an object that is there leads to it.
    pub fn add(&mut self, record: Record) -> ObjectId {
        self.new.push(record);
        ObjectId(self.first + self.new.len() as u32 - 1)
    }

    /// Whether the draft adds this object.
    pub fn is_new(&self, id: ObjectId) -> bool {
        id.0 >= self.first
    }

    /// A new object, or a record in one, to change. `None` for one of the document: those are changed with
    /// [`set`](Self::set) and the like.
    pub fn new_mut(&mut self, place: &Place) -> Option<&mut Record> {
        record_mut(self, place)
    }

    /// Where a place of the document is after the changes so far. `None` when what was there was removed.
    fn now(&self, place: &Place) -> Option<Place> {
        let mut place = place.clone();
        for index in self.shifts.get(&place.object).into_iter().flatten() {
            let (list, at, is_added) = match &self.changes[*index] {
                Change::Insert { list, index, .. } => (list, *index, true),
                Change::Remove { list, index } => (list, *index, false),
                // Another record or list, so what was in the old one is gone
                Change::Set { at, .. } => {
                    match place.steps.starts_with(&at.steps) && place.steps.len() > at.steps.len() {
                        true => return None,
                        false => continue,
                    }
                }
            };
            if !place.steps.starts_with(&list.steps) {
                continue;
            }
            let Some(Step::Item(item)) = place.steps.get_mut(list.steps.len()) else { continue };
            match (*item as usize).cmp(&at) {
                std::cmp::Ordering::Less => {}
                std::cmp::Ordering::Equal if !is_added => return None,
                _ if is_added => *item += 1,
                _ => *item -= 1,
            }
        }
        Some(place)
    }

    fn change(&mut self, change: Change) {
        let is_value =
            matches!(&change, Change::Set { value, .. } if !matches!(value, Value::Record(_) | Value::Array(_)));
        if !is_value {
            self.shifts.entry(change.object()).or_default().push(self.changes.len());
        }
        self.changes.push(change);
    }

    /// Sets a field or an element. What the draft removed already isn't changed any more.
    pub fn set(&mut self, at: &Place, value: impl Into<Value>) -> Result<()> {
        let value = value.into();
        if let Value::Array(array) = &value {
            self.lens.insert(at.clone(), array.items.len());
        }
        if self.is_new(at.object) {
            return set(self, at, value).map(drop);
        }
        if !at.exists(self.document) {
            return Err(gone());
        }
        if let Some(at) = self.now(at) {
            self.change(Change::Set { at, value });
        }
        Ok(())
    }

    /// Sets the element that a list has at an index at this point of the edit (`HavokChangeField.cs` with an index).
    pub fn set_item(&mut self, list: &Place, index: usize, value: impl Into<Value>) -> Result<()> {
        if index >= self.len(list)? {
            return Err(gone());
        }
        if self.is_new(list.object) {
            return set(self, &list.item(index), value.into()).map(drop);
        }
        if let Some(list) = self.now(list) {
            self.change(Change::Set { at: list.item(index), value: value.into() });
        }
        Ok(())
    }

    /// Sets a field of a record by its name.
    pub fn set_field(&mut self, record: &Place, field: &str, value: impl Into<Value>) -> Result<()> {
        let place = record.field(self, field).ok_or_else(|| self.no_field(record, field))?;
        self.set(&place, value)
    }

    fn no_field(&self, record: &Place, field: &str) -> AppError {
        match record.record(self) {
            Some(record) => AppError::internal(format!("{} has no field \"{field}\"", record.ty())),
            None => gone(),
        }
    }

    /// The number of elements that a list has at this point of the edit.
    pub fn len(&self, list: &Place) -> Result<usize> {
        match self.lens.get(list).filter(|_| !self.is_new(list.object)) {
            Some(len) => Ok(*len),
            None => list.items(self).map(Items::len).ok_or_else(gone),
        }
    }

    /// Puts an element into a list. Behind its end means at its end, as in `HavokAddListEntry.cs`.
    pub fn insert(&mut self, list: &Place, index: usize, value: impl Into<Value>) -> Result<()> {
        let len = self.len(list)?;
        let index = index.min(len);
        if self.is_new(list.object) {
            insert(self, list, index, value.into())?;
        } else if let Some(list) = self.now(list) {
            self.change(Change::Insert { list, index, value: value.into() });
        }
        self.lens.insert(list.clone(), len + 1);
        Ok(())
    }

    /// Adds an element at the end of a list, and gives its index.
    pub fn push(&mut self, list: &Place, value: impl Into<Value>) -> Result<usize> {
        let index = self.len(list)?;
        self.insert(list, index, value)?;
        Ok(index)
    }

    /// Adds an element at the end of a list of a record.
    pub fn push_field(&mut self, record: &Place, field: &str, value: impl Into<Value>) -> Result<usize> {
        let list = record.field(self, field).ok_or_else(|| self.no_field(record, field))?;
        self.push(&list, value)
    }

    pub fn remove(&mut self, list: &Place, index: usize) -> Result<()> {
        let len = self.len(list)?;
        if index >= len {
            return Err(gone());
        }
        if self.is_new(list.object) {
            remove(self, list, index)?;
        } else if let Some(list) = self.now(list) {
            self.change(Change::Remove { list, index });
        }
        self.lens.insert(list.clone(), len - 1);
        Ok(())
    }

    /// Fails when a new object refers to one that doesn't exist.
    pub fn finish(self) -> Result<Edits> {
        for record in &self.new {
            if pointers(record).into_iter().any(|id| self.object(id).is_none()) {
                return Err(AppError::internal(format!(
                    "The new {} refers to an object that doesn't exist",
                    record.ty()
                )));
            }
        }
        Ok(Edits { first: self.first, new: self.new, changes: self.changes })
    }
}
