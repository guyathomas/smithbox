use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::{DocId, Part};
use sb_mapfiles::Mfr;
use sb_nav::{Mcg, Mcp, Ngp, Nvc, Nvm};
use sb_project::vfs::VfsPath;

use super::edges::EdgeFiles;
use super::walls::WallFiles;
use crate::session::FileKind;

/// The files beside the MSB of the open maps that are held whole (`MfrBank`, `WallBank`, `EdgeBank`, `NvmBank`, `NgpBank`
/// and the NVC files of `NavigationBank`).
///
/// They are there from when the map is loaded. A map that has none of a kind that can be made has an empty one.
#[derive(Debug, Default)]
pub struct CompanionFiles {
    pub(super) files: HashMap<DocId, CompanionFile>,
}

impl Part for CompanionFiles {}

#[derive(Debug, Clone)]
pub struct CompanionFile {
    pub(super) map: DocId,
    pub(super) path: VfsPath,
    pub(super) content: Companion,
    /// What is on the disk.
    pub(super) saved: Companion,
}

/// What a file holds, or several that are saved together.
#[derive(Debug, Clone, PartialEq)]
pub enum Companion {
    /// Where nothing may be built or summoned in Elden Ring. `None` without a file.
    Regions(Option<Arc<Mfr>>),
    Walls(WallFiles),
    Edges(EdgeFiles),
    /// The nav meshes of Demon's Souls and Dark Souls.
    Nvm(NvmFiles),
    /// The nav meshes of Dark Souls II.
    Ngp(Arc<Ngp>),
    /// Connections between the nav meshes of two maps. `None` without a file.
    Nvc(Option<Arc<Nvc>>),
}

/// The nav meshes of a map with the two files that connect them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NvmFiles {
    /// By their names without extension, in the order of the binder.
    pub files: Vec<(String, Arc<Nvm>)>,
    pub mcp: Option<Arc<Mcp>>,
    pub mcg: Option<Arc<Mcg>>,
}

impl Companion {
    pub fn kind(&self) -> FileKind {
        match self {
            Self::Regions(_) => FileKind::MFR,
            Self::Walls(_) => FileKind::Wall,
            Self::Edges(_) => FileKind::Edge,
            Self::Nvm(_) | Self::Ngp(_) => FileKind::Navmesh,
            Self::Nvc(_) => FileKind::NVC,
        }
    }

    /// Whether one of these can take the place of the other.
    pub(super) fn is_like(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

impl NvmFiles {
    pub fn find(&self, name: &str) -> Option<&Arc<Nvm>> {
        self.files.iter().find(|(other, _)| other.eq_ignore_ascii_case(name)).map(|(_, nvm)| nvm)
    }
}

impl CompanionFile {
    pub fn content(&self) -> &Companion {
        &self.content
    }

    /// Whether it isn't on the disk as it is here (`MfrBank.IsModified`).
    pub fn is_unsaved(&self) -> bool {
        self.content != self.saved
    }
}

impl CompanionFiles {
    /// The files of a map, in no order.
    pub fn of(&self, map: DocId) -> impl Iterator<Item = (DocId, &CompanionFile)> {
        self.files.iter().filter(move |(_, file)| file.map == map).map(|(doc, file)| (*doc, file))
    }

    /// The file of a map that there is only one of. `None` when the game has none, or it can't be read.
    pub fn find(&self, map: DocId, kind: FileKind) -> Option<(DocId, &Companion)> {
        self.of(map).find(|(_, file)| file.content.kind() == kind).map(|(doc, file)| (doc, &file.content))
    }

    pub fn regions(&self, map: DocId) -> Option<&Arc<Mfr>> {
        match self.find(map, FileKind::MFR)?.1 {
            Companion::Regions(regions) => regions.as_ref(),
            _ => None,
        }
    }

    pub fn walls(&self, map: DocId) -> Option<&WallFiles> {
        match self.find(map, FileKind::Wall)?.1 {
            Companion::Walls(walls) => Some(walls),
            _ => None,
        }
    }

    pub fn edges(&self, map: DocId) -> Option<&EdgeFiles> {
        match self.find(map, FileKind::Edge)?.1 {
            Companion::Edges(edges) => Some(edges),
            _ => None,
        }
    }

    pub fn nvm(&self, map: DocId) -> Option<&NvmFiles> {
        match self.find(map, FileKind::Navmesh)?.1 {
            Companion::Nvm(nvm) => Some(nvm),
            _ => None,
        }
    }

    pub fn ngp(&self, map: DocId) -> Option<&Arc<Ngp>> {
        match self.find(map, FileKind::Navmesh)?.1 {
            Companion::Ngp(ngp) => Some(ngp),
            _ => None,
        }
    }

    /// The NVC files that name a map, by their names.
    pub fn nvcs(&self, map: DocId) -> Vec<(String, Arc<Nvc>)> {
        let nvc = |(_, file): (_, &CompanionFile)| match &file.content {
            Companion::Nvc(Some(nvc)) => Some((super::stem(file.path.file_name()).to_owned(), nvc.clone())),
            _ => None,
        };
        let mut nvcs: Vec<_> = self.of(map).filter_map(nvc).collect();
        nvcs.sort_by(|a, b| a.0.cmp(&b.0));
        nvcs
    }

    /// The document of an NVC file as this map has it.
    pub(super) fn nvc_doc(&self, map: DocId, name: &str) -> Option<DocId> {
        let is_it = |file: &CompanionFile| {
            matches!(file.content, Companion::Nvc(_)) && super::stem(file.path.file_name()) == name
        };
        self.of(map).find(|(_, file)| is_it(file)).map(|(doc, _)| doc)
    }

    /// An NVC file is that of two maps. Each has a document for it, and these always hold the same.
    pub(super) fn same_file(&self, doc: DocId) -> Vec<DocId> {
        let Some(file) = self.files.get(&doc) else { return Vec::new() };
        let others = self.files.iter().filter(|(other, held)| **other != doc && held.path == file.path);
        others.map(|(other, _)| *other).collect()
    }
}
