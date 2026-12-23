use std::any::Any;
use std::sync::Arc;

use sb_contract::DocId;
use sb_fields::{FieldPath, Object};
use sb_io::Vector3;
use sb_maps::read::{MapEntry, MapObject};

use super::EntityKind;

/// One object of an open map (`Entity`, `MsbEntity`). Its id is one of the project's, stays the same as long as the project is
/// open, and comes back when a deletion is undone.
#[derive(Debug, Clone)]
pub struct Entity {
    pub(super) kind: EntityKind,
    pub(super) data: EntityData,
    pub(super) parent: Option<u32>,
    pub(super) children: Vec<u32>,
    /// For the node of a file beside the MSB.
    pub(super) file: Option<DocId>,
}

/// What an object holds (`WrappedObject`).
#[derive(Debug, Clone)]
pub enum EntityData {
    /// An entry of the MSB.
    Entry(Arc<dyn MapEntry>),
    /// An object of another file, or a [`Node`].
    Object(Arc<dyn MapObject>),
    /// A part of what another object holds, such as one nav mesh of the whole file.
    Inside { of: u32, path: FieldPath },
    /// Dark Souls II: a row of one of the map's params, which the Param Editor has. A generator has two that are shown
    /// as one object: its row, and that of its location.
    Rows { row: u32, location: Option<u32> },
    /// The objects under it are those of a file with this name.
    File(String),
}

/// A place in the map that is only shown, never saved (`MapTransformNode`).
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub name: String,
    pub position: Vector3,
    /// In degrees.
    pub rotation: Vector3,
    pub scale: Vector3,
}

impl Default for Node {
    fn default() -> Self {
        Self {
            name: String::new(),
            position: Vector3::default(),
            rotation: Vector3::default(),
            scale: Vector3 { x: 1.0, y: 1.0, z: 1.0 },
        }
    }
}

sb_fields::fields! {
    Node as "StudioCore.Editors.MapEditor.MapTransformNode" {
        name "Name",
        position "Position",
        rotation "Rotation",
        scale "Scale",
    }
}

impl Entity {
    pub fn kind(&self) -> EntityKind {
        self.kind
    }

    pub fn data(&self) -> &EntityData {
        &self.data
    }

    /// `None` for the root of the map, and for models.
    pub fn parent(&self) -> Option<u32> {
        self.parent
    }

    pub fn children(&self) -> &[u32] {
        &self.children
    }

    /// The file beside the MSB that the objects under it are saved to.
    pub fn file(&self) -> Option<DocId> {
        self.file
    }

    /// The entry of the MSB that it is.
    pub fn entry(&self) -> Option<&dyn MapEntry> {
        match &self.data {
            EntityData::Entry(entry) => Some(entry.as_ref()),
            _ => None,
        }
    }
}

impl EntityData {
    pub fn entry(entry: impl MapEntry) -> Self {
        Self::Entry(Arc::new(entry))
    }

    pub fn object(object: impl MapObject) -> Self {
        Self::Object(Arc::new(object))
    }

    /// What it holds, if that is of this type: `data.downcast_ref::<Light>()`.
    pub fn downcast_ref<T: MapObject>(&self) -> Option<&T> {
        let held: &dyn Any = match self {
            Self::Entry(entry) => entry.as_ref(),
            Self::Object(object) => object.as_ref(),
            _ => return None,
        };
        held.downcast_ref()
    }

    /// `None` when it has nothing of its own.
    pub(super) fn own(&self) -> Option<&dyn Object> {
        match self {
            Self::Entry(entry) => Some(entry.as_ref()),
            Self::Object(object) => Some(object.as_ref()),
            _ => None,
        }
    }

    /// To change what it holds. A copy is made first when something else has it too, such as a save or a step to undo.
    pub(super) fn own_mut(&mut self) -> Option<&mut dyn Object> {
        match self {
            Self::Entry(entry) => {
                if Arc::get_mut(entry).is_none() {
                    *entry = entry.copy_entry();
                }
                Arc::get_mut(entry).map(|entry| entry as &mut dyn Object)
            }
            Self::Object(object) => {
                if Arc::get_mut(object).is_none() {
                    *object = object.copy();
                }
                Arc::get_mut(object).map(|object| object as &mut dyn Object)
            }
            _ => None,
        }
    }
}

impl PartialEq for EntityData {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Entry(a), Self::Entry(b)) => a.equals(b.as_ref()),
            (Self::Object(a), Self::Object(b)) => a.equals(b.as_ref()),
            (Self::Inside { of: a, path: x }, Self::Inside { of: b, path: y }) => (a, x) == (b, y),
            (Self::Rows { row: a, location: x }, Self::Rows { row: b, location: y }) => (a, x) == (b, y),
            (Self::File(a), Self::File(b)) => a == b,
            _ => false,
        }
    }
}

impl PartialEq for Entity {
    fn eq(&self, other: &Self) -> bool {
        (self.kind, self.parent, self.file) == (other.kind, other.parent, other.file)
            && self.children == other.children
            && self.data == other.data
    }
}
