use crate::file::{ReadCx, Sections, WriteCx};
use crate::{EmptyParam, Entry, Kind, MissingReference, Param, Shape};
use sb_fields::{Object, ObjectValue, TypeRef};
use sb_io::{Error, Reader, Result, Writer};

/// A map file of any game.
pub trait Msb {
    /// The params with their C# property names, in the order of the file.
    fn params(&self) -> Vec<(&'static str, &dyn MsbParam)>;

    fn params_mut(&mut self) -> Vec<(&'static str, &mut dyn MsbParam)>;

    /// The names that no entry has. With any of them the file can't be written.
    fn missing_references(&self) -> Result<Vec<MissingReference>>;

    fn param(&self, name: &str) -> Option<&dyn MsbParam> {
        self.params().into_iter().find(|(label, _)| *label == name).map(|(_, param)| param)
    }

    fn param_mut(&mut self, name: &str) -> Option<&mut dyn MsbParam> {
        self.params_mut().into_iter().find(|(label, _)| *label == name).map(|(_, param)| param)
    }
}

/// A param of any game.
pub trait MsbParam {
    fn version(&self) -> i32;

    /// The kinds its entries can have.
    fn kinds(&self) -> &'static [Kind];

    /// The type of the kind at an index of `kinds`.
    fn describe_kind(&self, kind: usize) -> Option<TypeRef>;

    fn len(&self) -> usize;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn entry(&self, index: usize) -> Option<&dyn MsbEntry>;

    fn entry_mut(&mut self, index: usize) -> Option<&mut dyn MsbEntry>;

    /// Adds an entry from a copy of its fields; [`ObjectValue::new`] of a kind's type is a new one.
    fn insert(&mut self, index: usize, entry: &ObjectValue) -> Result<()>;

    /// Removes an entry and returns its fields.
    fn remove(&mut self, index: usize) -> Option<ObjectValue>;
}

/// An entry of any game.
pub trait MsbEntry: Object {
    fn kind(&self) -> &'static Kind;
    fn name(&self) -> &str;
    fn set_name(&mut self, name: String);
    fn shape(&self) -> Option<&Shape>;
}

impl<E: Entry> MsbEntry for E {
    fn kind(&self) -> &'static Kind {
        Entry::kind(self)
    }

    fn name(&self) -> &str {
        Entry::name(self)
    }

    fn set_name(&mut self, name: String) {
        Entry::set_name(self, name);
    }

    fn shape(&self) -> Option<&Shape> {
        Entry::shape(self)
    }
}

impl<E: Entry> MsbParam for Param<E> {
    fn version(&self) -> i32 {
        self.version
    }

    fn kinds(&self) -> &'static [Kind] {
        E::KINDS
    }

    fn describe_kind(&self, kind: usize) -> Option<TypeRef> {
        (kind < E::KINDS.len()).then(|| E::describe_kind(kind))
    }

    fn len(&self) -> usize {
        self.entries.len()
    }

    fn entry(&self, index: usize) -> Option<&dyn MsbEntry> {
        self.entries.get(index).map(|entry| entry as &dyn MsbEntry)
    }

    fn entry_mut(&mut self, index: usize) -> Option<&mut dyn MsbEntry> {
        self.entries.get_mut(index).map(|entry| entry as &mut dyn MsbEntry)
    }

    fn insert(&mut self, index: usize, entry: &ObjectValue) -> Result<()> {
        if index > self.entries.len() {
            return Err(Error::invalid_operation(format!("There is no place {index} in the list")));
        }
        let entry = E::from_value(entry).map_err(|error| Error::invalid_operation(error.to_string()))?;
        self.entries.insert(index, entry);
        Ok(())
    }

    fn remove(&mut self, index: usize) -> Option<ObjectValue> {
        (index < self.entries.len()).then(|| sb_fields::snapshot(&self.entries.remove(index)))
    }
}

impl MsbParam for EmptyParam {
    fn version(&self) -> i32 {
        self.version
    }

    fn kinds(&self) -> &'static [Kind] {
        &[]
    }

    fn describe_kind(&self, _kind: usize) -> Option<TypeRef> {
        None
    }

    fn len(&self) -> usize {
        0
    }

    fn entry(&self, _index: usize) -> Option<&dyn MsbEntry> {
        None
    }

    fn entry_mut(&mut self, _index: usize) -> Option<&mut dyn MsbEntry> {
        None
    }

    fn insert(&mut self, _index: usize, _entry: &ObjectValue) -> Result<()> {
        Err(Error::invalid_operation("Nothing can be added to this list"))
    }

    fn remove(&mut self, _index: usize) -> Option<ObjectValue> {
        None
    }
}

/// The data of a kind that adds nothing to what all entries have.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoData {}

sb_fields::fields! {
    NoData as "SoulsFormats.MSB+NoData" {}
}

impl<S> Sections<S> for NoData {
    fn can_have(&self, _section: S) -> bool {
        false
    }

    fn has(&self, _section: S) -> bool {
        false
    }

    fn read_section(&mut self, _section: S, _r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        Ok(())
    }

    fn write_section(&self, _section: S, _w: &mut Writer, _cx: &mut WriteCx) -> Result<()> {
        Ok(())
    }
}
