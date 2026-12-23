use super::file::with_map;
use super::MapFile;
use sb_contract::{AppError, Result};
use sb_fields::Object;
use sb_msb::{Entry, MsbEntry, Param, ParamId};
use std::any::Any;
use std::fmt::Debug;
use std::sync::Arc;

/// An object of any file of a map, apart from that file. Everything that has fields is one.
pub trait MapObject: Object + Any + Debug + Send + Sync {
    fn copy(&self) -> Arc<dyn MapObject>;
    fn equals(&self, other: &dyn MapObject) -> bool;
}

impl<T: Object + Any + Clone + Debug + PartialEq + Send + Sync> MapObject for T {
    fn copy(&self) -> Arc<dyn MapObject> {
        Arc::new(self.clone())
    }

    fn equals(&self, other: &dyn MapObject) -> bool {
        (other as &dyn Any).downcast_ref::<T>() == Some(self)
    }
}

/// An entry of any map, apart from that map.
pub trait MapEntry: MapObject + MsbEntry {
    fn copy_entry(&self) -> Arc<dyn MapEntry>;

    /// The list it goes in.
    fn param(&self) -> ParamId;

    /// The index of its kind in `kinds`.
    fn kind_index(&self) -> usize;

    /// A new entry of another kind of the same list with every field that both have (`EntChangeTypeAction`). `None` when
    /// there is no such kind.
    fn to_kind(&self, kind: usize) -> Option<Arc<dyn MapEntry>>;
}

impl<E: Entry + Any + Send + Sync> MapEntry for E {
    fn copy_entry(&self) -> Arc<dyn MapEntry> {
        Arc::new(self.clone())
    }

    fn param(&self) -> ParamId {
        E::PARAM
    }

    fn kind_index(&self) -> usize {
        Entry::kind_index(self)
    }

    fn to_kind(&self, kind: usize) -> Option<Arc<dyn MapEntry>> {
        (kind < E::KINDS.len()).then(|| Arc::new(self.change_kind(kind)) as Arc<dyn MapEntry>)
    }
}

/// The entries of a map that are objects of their own in the Map Editor, each list in the order of the file.
#[derive(Debug, Clone, Default)]
pub struct MapEntries {
    pub models: Vec<Arc<dyn MapEntry>>,
    pub parts: Vec<Arc<dyn MapEntry>>,
    pub regions: Vec<Arc<dyn MapEntry>>,
    pub events: Vec<Arc<dyn MapEntry>>,
    /// Dark Souls II and III. Those of Sekiro stay in the map.
    pub part_poses: Vec<Arc<dyn MapEntry>>,
}

impl MapFile {
    /// Takes the entries out. What stays is what [`MapFile::for_saving`] keeps.
    pub fn take_entries(&mut self) -> MapEntries {
        let mut entries = with_map!(self, msb => MapEntries {
            models: taken(&mut msb.models),
            parts: taken(&mut msb.parts),
            regions: taken(&mut msb.regions),
            events: taken(&mut msb.events),
            part_poses: Vec::new(),
        });
        match self {
            Self::DS2(msb) => entries.part_poses = taken(&mut msb.part_poses),
            Self::DS3(msb) => entries.part_poses = taken(&mut msb.parts_poses),
            _ => {}
        }
        entries
    }

    /// Adds a copy of an entry at the end of its list. Fails for one of another game.
    pub fn add_entry(&mut self, entry: &dyn MapEntry) -> Result<()> {
        let is_added = match (entry.param(), &mut *self) {
            (ParamId::PartsPoses, Self::DS2(msb)) => add(&mut msb.part_poses, entry),
            (ParamId::PartsPoses, Self::DS3(msb)) => add(&mut msb.parts_poses, entry),
            (ParamId::PartsPoses, _) => false,
            (param, map) => with_map!(map, msb => match param {
                ParamId::Models => add(&mut msb.models, entry),
                ParamId::Parts => add(&mut msb.parts, entry),
                ParamId::Regions => add(&mut msb.regions, entry),
                ParamId::Events => add(&mut msb.events, entry),
                _ => false,
            }),
        };
        if is_added {
            return Ok(());
        }
        Err(AppError::invalid(format!("A {} can't be in this map", entry.object_type().name)))
    }

    /// Whether [`add_entry`](Self::add_entry) takes the entry: it is one of the same game.
    pub fn accepts(&self, entry: &dyn MapEntry) -> bool {
        let entry = entry as &dyn Any;
        match self {
            Self::DS2(msb) if accepts(&msb.part_poses, entry) => return true,
            Self::DS3(msb) if accepts(&msb.parts_poses, entry) => return true,
            _ => {}
        }
        with_map!(self, msb => {
            accepts(&msb.models, entry)
                || accepts(&msb.parts, entry)
                || accepts(&msb.regions, entry)
                || accepts(&msb.events, entry)
        })
    }
}

fn taken<E: Entry + Any + Send + Sync>(param: &mut Param<E>) -> Vec<Arc<dyn MapEntry>> {
    param.entries.drain(..).map(|entry| Arc::new(entry) as Arc<dyn MapEntry>).collect()
}

fn add<E: Entry + Any>(param: &mut Param<E>, entry: &dyn MapEntry) -> bool {
    let entry = (entry as &dyn Any).downcast_ref::<E>();
    param.entries.extend(entry.cloned());
    entry.is_some()
}

fn accepts<E: Entry + Any>(_: &Param<E>, entry: &dyn Any) -> bool {
    entry.is::<E>()
}
