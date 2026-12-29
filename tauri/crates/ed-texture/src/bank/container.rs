use std::collections::HashMap;
use std::sync::Arc;

use super::reading::AnyBinder;
use sb_assets::tpf::{Texture, Tpf};
use sb_containers::binder::FileFlags;
use sb_containers::DcxType;
use sb_contract::DocId;
use sb_project::project_model::FileEntry;
use sb_project::vfs::VfsPath;
use sha2::{Digest, Sha256};

/// The bytes of a member include inner DCX compression, before TPF decoding.
/// Key by the editor's unique file ID because names and binder IDs may repeat.
#[derive(Debug, Default)]
pub(super) struct Members {
    /// Empty binder with the version, flags and encoding actually in use.
    pub template: Option<(AnyBinder, DcxType)>,
    pub hashes: HashMap<u32, [u8; 32]>,
    pub untracked: bool,
}

pub(super) fn fingerprint(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// An open container: a binder with TPFs, such as `/chr/c2010_h.texbnd.dcx`, or a loose TPF, which counts as a binder with one
/// file.
#[derive(Debug, Clone)]
pub struct Container {
    pub doc: DocId,
    pub entry: FileEntry,
    pub kind: ContainerKind,
    /// An ID-less binder can still assign numbers to pending insertions in memory.
    pub(super) has_ids: bool,
    /// Whether it was read from the project, or saved to it, and not only from the game.
    pub(super) is_own: bool,
    pub(super) members: Arc<Members>,
    files: Vec<ContainerFile>,
    /// Includes files deleted by an edit, so a save can verify which occurrence it would remove.
    pub(super) originals: Arc<HashMap<Place, Original>>,
    /// How many times it was saved. A file that wasn't in the container at the last save has an older number.
    saves: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerKind {
    /// A TPF by itself.
    Loose,
    Binder,
    /// A `.tpfbhd` with the names and a `.tpfbdt` with the data.
    Packed,
}

/// One file in a [`Container`]. Clones share the textures until one of them is changed.
#[derive(Debug, Clone)]
pub struct ContainerFile {
    pub id: u32,
    /// The name in the binder, often a full path of FromSoftware's machines. Of a loose TPF it is that of the container.
    pub name: Arc<str>,
    /// The number the binder gives it.
    pub number: i32,
    pub flags: FileFlags,
    /// How the binder compresses it, if its flags say so.
    pub compression: DcxType,
    content: Content,
    saved: Option<Saved>,
    is_modified: bool,
}

#[derive(Debug, Clone)]
pub enum Content {
    Tpf(TpfContent),
    /// A TPF that couldn't be read. Saving keeps its bytes.
    Unreadable,
    /// An empty file, or one that isn't a TPF. Saving keeps its bytes.
    Other,
}

/// A TPF with an id for each of its textures.
#[derive(Debug, Clone)]
pub struct TpfContent {
    pub tpf: Arc<Tpf>,
    ids: Arc<Vec<u32>>,
    /// Its own, inside of that of the binder.
    pub compression: DcxType,
}

/// A file as the container on the disk has it.
#[derive(Debug, Clone)]
struct Saved {
    place: Place,
    content: Content,
    saves: u32,
}

/// Where the bytes of a file are in the container on the disk. Several files can have the same name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct Place {
    pub name: Arc<str>,
    /// How many files before it have the same name.
    pub occurrence: usize,
}

/// Binder IDs as well as names can repeat. Share the original texture data with the undo history.
#[derive(Debug, Clone)]
pub(super) struct Original {
    pub number: i32,
    pub flags: FileFlags,
    pub tpf: Option<Arc<Tpf>>,
}

impl Original {
    fn new(number: i32, flags: FileFlags, content: &Content) -> Self {
        let tpf = match content {
            Content::Tpf(content) => Some(content.tpf.clone()),
            _ => None,
        };
        Self { number, flags, tpf }
    }
}

/// Counts the files of each name.
#[derive(Debug, Default)]
pub(super) struct Places(HashMap<Arc<str>, usize>);

impl Places {
    pub fn next(&mut self, name: &Arc<str>) -> Place {
        let count = self.0.entry(name.clone()).or_default();
        *count += 1;
        Place { name: name.clone(), occurrence: *count - 1 }
    }
}

impl TpfContent {
    pub fn new(tpf: Tpf, ids: Vec<u32>, compression: DcxType) -> Self {
        Self { tpf: Arc::new(tpf), ids: Arc::new(ids), compression }
    }

    /// The ids of the textures, in their order.
    pub fn ids(&self) -> &[u32] {
        &self.ids
    }

    pub fn textures(&self) -> impl ExactSizeIterator<Item = (u32, &Texture)> {
        self.ids.iter().copied().zip(&self.tpf.textures)
    }

    pub fn index_of(&self, texture: u32) -> Option<usize> {
        self.ids.iter().position(|id| *id == texture)
    }

    /// The textures and their ids, which have to stay as many.
    fn parts_mut(&mut self) -> (&mut Vec<Texture>, &mut Vec<u32>) {
        (&mut Arc::make_mut(&mut self.tpf).textures, Arc::make_mut(&mut self.ids))
    }

    fn is_same(&self, other: &Self) -> bool {
        let (own, others) = (&self.tpf.textures, &other.tpf.textures);
        Arc::ptr_eq(&self.tpf, &other.tpf)
            || own.len() == others.len() && own.iter().zip(others).all(|(own, other)| is_same_texture(own, other))
    }
}

/// Whether the TPF would be written the same with either. Data that was read or encoded again counts as other data, so that
/// large textures aren't compared with every edit.
fn is_same_texture(a: &Texture, b: &Texture) -> bool {
    let fields = |texture: &Texture| (texture.format, texture.r#type as u8, texture.mipmaps, texture.flags1);
    Arc::ptr_eq(&a.bytes, &b.bytes) && a.name == b.name && fields(a) == fields(b) && a.float_struct == b.float_struct
}

impl Content {
    fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Tpf(own), Self::Tpf(other)) => own.is_same(other),
            (Self::Unreadable, Self::Unreadable) | (Self::Other, Self::Other) => true,
            _ => false,
        }
    }
}

impl ContainerFile {
    /// One that isn't in the container on the disk yet.
    pub fn new(id: u32, name: String, number: i32, like: Option<&Self>, tpf: TpfContent) -> Self {
        Self {
            id,
            name: name.into(),
            number,
            flags: like.map_or(FileFlags::FLAG1, |like| like.flags),
            compression: like.map_or(DcxType::None, |like| like.compression),
            content: Content::Tpf(tpf),
            saved: None,
            is_modified: true,
        }
    }

    pub fn content(&self) -> &Content {
        &self.content
    }

    /// `None` when it couldn't be read or isn't one.
    pub fn tpf(&self) -> Option<&TpfContent> {
        match &self.content {
            Content::Tpf(tpf) => Some(tpf),
            Content::Unreadable | Content::Other => None,
        }
    }

    /// Whether it isn't as in the container on the disk. One that was changed and changed back is not modified.
    pub fn is_modified(&self) -> bool {
        self.is_modified
    }

    /// Whether its textures aren't those on the disk, and not only its name.
    pub(super) fn is_content_modified(&self) -> bool {
        self.is_modified && !self.saved.as_ref().is_some_and(|saved| saved.content.is_same(&self.content))
    }

    /// Where the file is in the container on the disk, also when it is modified.
    pub(super) fn place(&self, container: &Container) -> Option<&Place> {
        self.saved.as_ref().filter(|saved| saved.saves == container.saves).map(|saved| &saved.place)
    }

    /// Changes the textures and their ids. Whoever calls it calls [`update`](Self::update) afterwards.
    pub(super) fn parts_mut(&mut self) -> Option<(&mut Vec<Texture>, &mut Vec<u32>)> {
        match &mut self.content {
            Content::Tpf(tpf) => Some(tpf.parts_mut()),
            Content::Unreadable | Content::Other => None,
        }
    }

    pub(super) fn update(&mut self, saves: u32) {
        let is_saved = |saved: &Saved| {
            saved.saves == saves && saved.place.name == self.name && saved.content.is_same(&self.content)
        };
        self.is_modified = !self.saved.as_ref().is_some_and(is_saved);
    }
}

pub(super) struct ReadContainer {
    pub kind: ContainerKind,
    pub template: Option<(AnyBinder, DcxType)>,
    pub files: Vec<ReadFile>,
}

/// A file as it was read. The ids come when it is put into the bank.
#[derive(Debug, Clone)]
pub(super) struct ReadFile {
    pub name: Arc<str>,
    pub number: i32,
    pub flags: FileFlags,
    pub compression: DcxType,
    pub content: ReadContent,
}

#[derive(Debug, Clone)]
pub(super) enum ReadContent {
    Tpf(Tpf, DcxType, Option<[u8; 32]>),
    Unreadable,
    Other,
}

impl Container {
    /// `new_ids` gives as many ids as it is asked for.
    pub(super) fn new(
        doc: DocId,
        entry: FileEntry,
        read: ReadContainer,
        mut new_ids: impl FnMut(usize) -> Vec<u32>,
    ) -> Self {
        let ReadContainer { kind, template, files } = read;
        let has_ids = template.as_ref().is_some_and(|(binder, _)| binder.has_ids());
        let mut places = Places::default();
        let mut originals = HashMap::with_capacity(files.len());
        let mut members = Members { template, ..Members::default() };
        let ids = new_ids(files.len());
        let mut file = |(id, file): (u32, ReadFile)| {
            let content = match file.content {
                ReadContent::Tpf(tpf, compression, hash) => {
                    if let Some(hash) = hash {
                        members.hashes.insert(id, hash);
                    }
                    let ids = new_ids(tpf.textures.len());
                    Content::Tpf(TpfContent::new(tpf, ids, compression))
                }
                ReadContent::Unreadable => Content::Unreadable,
                ReadContent::Other => Content::Other,
            };
            let saved = Saved { place: places.next(&file.name), content: content.clone(), saves: 0 };
            originals.insert(saved.place.clone(), Original::new(file.number, file.flags, &content));
            ContainerFile {
                id,
                name: file.name,
                number: file.number,
                flags: file.flags,
                compression: file.compression,
                content,
                saved: Some(saved),
                is_modified: false,
            }
        };
        let files: Vec<_> = ids.into_iter().zip(files).map(&mut file).collect();
        Self {
            doc,
            entry,
            kind,
            has_ids,
            is_own: false,
            members: Arc::new(members),
            files,
            originals: Arc::new(originals),
            saves: 0,
        }
    }

    /// The files that a save writes: two for a packed one.
    pub fn paths(&self) -> Vec<VfsPath> {
        super::reading::paths_of(&self.entry.path)
    }

    /// All files in their order, also those that aren't TPFs.
    pub fn files(&self) -> &[ContainerFile] {
        &self.files
    }

    /// The files that are TPFs and could be read.
    pub fn tpfs(&self) -> impl Iterator<Item = (&ContainerFile, &TpfContent)> {
        self.files.iter().filter_map(|file| Some((file, file.tpf()?)))
    }

    /// Those that the list shows, which are the TPFs, also when they can't be read.
    pub(crate) fn shown_files(&self) -> impl Iterator<Item = &ContainerFile> {
        self.files.iter().filter(|file| !matches!(file.content(), Content::Other))
    }

    /// How many times it was saved since it was opened.
    pub(super) fn saves(&self) -> u32 {
        self.saves
    }

    pub(super) fn files_mut(&mut self) -> &mut Vec<ContainerFile> {
        &mut self.files
    }

    /// Notes that the files of `written`, a copy of this container from before, are on the disk now, in this order. Those that
    /// were removed since are in `gone`.
    pub(super) fn saved<'a>(&'a mut self, written: &Self, gone: impl Iterator<Item = &'a mut ContainerFile>) {
        self.saves += 1;
        let mut places = Places::default();
        let mut originals = HashMap::with_capacity(written.files.len());
        let on_disk = |file: &ContainerFile| {
            let saved = Saved { place: places.next(&file.name), content: file.content.clone(), saves: self.saves };
            originals.insert(saved.place.clone(), Original::new(file.number, file.flags, &file.content));
            (file.id, saved)
        };
        let mut saved: HashMap<_, _> = written.files.iter().map(on_disk).collect();
        self.originals = Arc::new(originals);
        for file in self.files.iter_mut().chain(gone) {
            file.saved = saved.remove(&file.id);
            file.update(self.saves);
        }
    }
}
