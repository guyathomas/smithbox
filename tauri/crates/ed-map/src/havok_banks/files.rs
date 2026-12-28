use std::sync::Arc;

use sb_contract::DocId;
use sb_havok::HavokDocument;
use sb_io::encoding::to_lower_invariant;
use sb_project::vfs::VfsPath;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::companion::SavedBytes;
use crate::session::FileKind;

/// The kinds of collision of a map (`HavokCollisionType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
pub enum Layer {
    High,
    Low,
    FallProtection,
}

impl Layer {
    /// In the order that their files are listed.
    pub const ALL: [Self; 3] = [Self::High, Self::Low, Self::FallProtection];

    /// What the names of its files begin with.
    pub fn letter(self) -> char {
        match self {
            Self::High => 'h',
            Self::Low => 'l',
            Self::FallProtection => 'f',
        }
    }

    /// The layer that a file is in by its name.
    pub fn of(name: &str) -> Option<Self> {
        let letter = name.chars().next()?.to_ascii_lowercase();
        Self::ALL.into_iter().find(|layer| layer.letter() == letter)
    }

    /// ListLooseCollision in DES and DS1 recognizes the high and low layers.
    pub(super) fn is_loose(name: &str) -> bool {
        name.to_ascii_lowercase().ends_with(".hkx") && matches!(Self::of(name), Some(Self::High | Self::Low))
    }
}

/// What is in a file, now or on the disk.
#[derive(Debug, Clone)]
pub(super) enum Content {
    /// There is no such file.
    Absent,
    /// What is on the disk, which wasn't read.
    Stored,
    /// A file that can't be read as Havok, kept so that it can be put back.
    Raw(Arc<[u8]>),
    Document(Arc<HavokDocument>),
}

impl Content {
    pub fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Absent, Self::Absent) | (Self::Stored, Self::Stored) => true,
            (Self::Raw(left), Self::Raw(right)) => Arc::ptr_eq(left, right),
            (Self::Document(left), Self::Document(right)) => Arc::ptr_eq(left, right),
            _ => false,
        }
    }
}

/// A Havok file of a map.
#[derive(Debug, Clone)]
pub struct HavokFile {
    name: String,
    /// In its binder. `None` for a loose file, and until a new one is saved.
    pub(super) id: Option<i32>,
    pub(super) content: Content,
    pub(super) saved: Content,
    /// Shared with pending saves so an early loose write remains known if a later one fails.
    pub(super) disk: SavedBytes,
    /// Whether reading it failed, which is in the log then.
    pub(super) is_broken: bool,
    pub(super) is_in_game: bool,
}

impl HavokFile {
    pub(super) fn listed(name: &str, id: Option<i32>, is_in_game: bool) -> Self {
        let name = name.to_owned();
        Self {
            name,
            id,
            content: Content::Stored,
            saved: Content::Stored,
            disk: Default::default(),
            is_broken: false,
            is_in_game,
        }
    }

    pub(super) fn new(name: &str) -> Self {
        Self { content: Content::Absent, saved: Content::Absent, ..Self::listed(name, None, false) }
    }

    /// `l30_00_00_00_000100.hkx.dcx` for a collision, and `n30_00_00_00_000100` for a nav mesh.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// `None` until it was [read](super::read_files), and when it can't be.
    pub fn document(&self) -> Option<&Arc<HavokDocument>> {
        match &self.content {
            Content::Document(document) => Some(document),
            _ => None,
        }
    }

    /// The game reads the set and the quarter of a nav mesh from it (`sb_navmesh::nav_model::BinderKind`).
    pub fn binder_id(&self) -> Option<i32> {
        self.id
    }

    pub fn is_unsaved(&self) -> bool {
        !self.content.is_same(&self.saved)
    }

    /// Whether the user added it or changed it since the last save (`IsAddedOrChangedCollision`).
    pub fn is_added_or_changed(&self) -> bool {
        !self.is_in_game || self.is_unsaved()
    }

    pub(super) fn is_there(&self) -> bool {
        !matches!(self.content, Content::Absent)
    }

    pub(super) fn is_named(&self, name: &str) -> bool {
        self.name.len() == name.len() && to_lower_invariant(&self.name) == to_lower_invariant(name)
    }
}

/// Where the files are.
#[derive(Debug, Clone)]
pub(super) enum Place {
    /// A binder. That of a collision is only the header, and its data is beside it.
    Binder(VfsPath),
    /// Each file is one in this folder, as in Demon's Souls and Dark Souls.
    Folder(VfsPath),
}

/// The files of a map that are saved together, which are one document.
#[derive(Debug, Clone)]
pub(super) struct Archive {
    pub map: DocId,
    pub kind: FileKind,
    /// The only layer in it. `None` for nav meshes and loose files.
    pub layer: Option<Layer>,
    pub place: Place,
    /// Also those that were removed, so that they can come back.
    pub files: Vec<HavokFile>,
}

impl Archive {
    pub fn find(&self, name: &str) -> Option<&HavokFile> {
        self.files.iter().find(|file| file.is_named(name))
    }

    pub fn find_mut(&mut self, name: &str) -> Option<&mut HavokFile> {
        self.files.iter_mut().find(|file| file.is_named(name))
    }

    pub fn there(&self) -> impl Iterator<Item = &HavokFile> {
        self.files.iter().filter(|file| file.is_there())
    }

    /// Whether a new file with this name goes here.
    pub fn takes(&self, name: &str) -> bool {
        if self.kind == FileKind::Navmesh {
            return true;
        }
        // Collision entries keep the whole filename. Adding a subpath or omitting
        // the expected extension would save a file that the next scan cannot see.
        if name.contains(['/', '\\', ':', '\0']) {
            return false;
        }
        match self.place {
            Place::Folder(_) => Layer::is_loose(name),
            Place::Binder(_) => name.ends_with(".hkx.dcx") && self.layer == Layer::of(name),
        }
    }
}
