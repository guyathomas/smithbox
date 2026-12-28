use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::DocId;
use sb_project::vfs::VfsPath;

use super::entries::{EntryIds, Touched};
use crate::material::{Change, Material, MaterialSource};

/// A binder with materials, such as `/material/allmaterial.matbinbnd.dcx`.
#[derive(Debug, Clone)]
pub struct Binder {
    pub doc: DocId,
    pub source: MaterialSource,
    pub path: VfsPath,
    /// The file name without its extensions.
    pub name: String,
    /// Whether it was read from the project, or saved to it, and not only from the game.
    pub(super) is_own: bool,
    files: Vec<MaterialFile>,
    /// The original occurrences, including ones removed or renamed in the editor.
    on_disk: Arc<HashMap<Place, Content>>,
    /// How many times it was saved. A file that wasn't in the binder at the last save has an older number.
    saves: u32,
}

/// One file in a [`Binder`]. Clones share the material until one of them is changed.
#[derive(Debug, Clone)]
pub struct MaterialFile {
    pub id: u32,
    /// The name in the binder, a full path of FromSoftware's machines.
    pub key: Arc<str>,
    content: Content,
    saved: Option<Saved>,
    is_modified: bool,
    /// Made when the material is changed first.
    entries: Option<Box<EntryIds>>,
}

#[derive(Debug, Clone)]
pub enum Content {
    Material(Arc<Material>),
    /// A material that couldn't be read. Saving keeps its bytes.
    Unreadable,
    /// A file that isn't a material. Saving keeps its bytes.
    Other,
}

/// A file as the binder on the disk has it.
#[derive(Debug, Clone)]
struct Saved {
    place: Place,
    content: Content,
    saves: u32,
}

/// Where the bytes of a file are in the binder on the disk. Several files can have the same name, so that alone would not do.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct Place {
    pub key: Arc<str>,
    /// How many files before it have the same name.
    pub occurrence: usize,
}

/// Counts the files of each name.
#[derive(Default)]
pub(super) struct Places(HashMap<Arc<str>, usize>);

impl Places {
    pub fn contains(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }

    pub fn next(&mut self, key: &Arc<str>) -> Place {
        let count = self.0.entry(key.clone()).or_default();
        *count += 1;
        Place { key: key.clone(), occurrence: *count - 1 }
    }
}

impl Content {
    /// Whether two contents are the same to a file. What can't be read never changes.
    fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Material(a), Self::Material(b)) => Arc::ptr_eq(a, b) || a.is_same(b),
            (Self::Unreadable, Self::Unreadable) | (Self::Other, Self::Other) => true,
            _ => false,
        }
    }
}

impl MaterialFile {
    /// One that isn't in the binder on the disk yet.
    pub(crate) fn new(id: u32, key: Arc<str>, material: Material) -> Self {
        Self { id, key, content: Content::Material(Arc::new(material)), saved: None, is_modified: true, entries: None }
    }

    pub fn content(&self) -> &Content {
        &self.content
    }

    /// `None` when it couldn't be read or isn't one.
    pub fn material(&self) -> Option<&Arc<Material>> {
        match &self.content {
            Content::Material(material) => Some(material),
            Content::Unreadable | Content::Other => None,
        }
    }

    /// Whether it isn't as in the binder on the disk. One that was changed and changed back is not modified.
    pub fn is_modified(&self) -> bool {
        self.is_modified
    }

    /// Where the file is in the binder on the disk, also when it is modified.
    pub(super) fn place(&self, binder: &Binder) -> Option<&Place> {
        self.saved.as_ref().filter(|saved| saved.saves == binder.saves).map(|saved| &saved.place)
    }

    pub(super) fn change(&mut self, change: &mut Change, touched: &mut Touched) -> Option<Change> {
        let Content::Material(material) = &mut self.content else { return None };
        let entries = self.entries.get_or_insert_with(|| Box::new(EntryIds::new(material)));
        entries.change(Arc::make_mut(material), change, touched)
    }

    fn update(&mut self, saves: u32) {
        let is_saved =
            |saved: &Saved| saved.saves == saves && saved.place.key == self.key && saved.content.is_same(&self.content);
        self.is_modified = !self.saved.as_ref().is_some_and(is_saved);
    }
}

impl Binder {
    fn snapshot<'a>(saved: impl Iterator<Item = &'a Saved>) -> Arc<HashMap<Place, Content>> {
        Arc::new(saved.map(|item| (item.place.clone(), item.content.clone())).collect())
    }

    /// As it was read. The ids are 0 until it is a document.
    pub(super) fn new(source: MaterialSource, path: VfsPath, name: String, files: Vec<(Arc<str>, Content)>) -> Self {
        let mut places = Places::default();
        let file = |(key, content): (Arc<str>, Content)| {
            let saved = Saved { place: places.next(&key), content: content.clone(), saves: 0 };
            MaterialFile { id: 0, key, content, saved: Some(saved), is_modified: false, entries: None }
        };
        let files: Vec<_> = files.into_iter().map(file).collect();
        let on_disk = Self::snapshot(files.iter().filter_map(|file| file.saved.as_ref()));
        Self { doc: DocId(0), source, path, name, is_own: false, files, on_disk, saves: 0 }
    }

    pub(super) fn set_ids(&mut self, doc: DocId, ids: std::ops::Range<u32>) {
        self.doc = doc;
        self.files.iter_mut().zip(ids).for_each(|(file, id)| file.id = id);
    }

    /// How many times it was saved since it was read.
    pub(super) fn saves(&self) -> u32 {
        self.saves
    }

    /// All files in their order, also those that aren't materials.
    pub fn files(&self) -> &[MaterialFile] {
        &self.files
    }

    pub(super) fn on_disk(&self) -> &HashMap<Place, Content> {
        &self.on_disk
    }

    pub(super) fn change(&mut self, index: usize, change: &mut Change, touched: &mut Touched) -> Option<Change> {
        let back = self.files[index].change(change, touched)?;
        self.files[index].update(self.saves);
        Some(back)
    }

    /// Uses the materials of `own` for those that are the same, so that they are in memory once.
    pub(super) fn share(&mut self, own: &Self) {
        let own: HashMap<_, _> = own.files.iter().filter_map(|file| Some((&file.key, file.material()?))).collect();
        for file in &mut self.files {
            if let (Content::Material(material), Some(own)) = (&mut file.content, own.get(&file.key)) {
                if material.is_same(own) {
                    *material = (*own).clone();
                }
            }
        }
    }

    pub(super) fn rename(&mut self, index: usize, key: Arc<str>) -> Arc<str> {
        let file = &mut self.files[index];
        let old = std::mem::replace(&mut file.key, key);
        file.update(self.saves);
        old
    }

    pub(super) fn insert(&mut self, index: usize, mut file: MaterialFile) {
        // The binder can have been saved without it
        file.update(self.saves);
        self.files.insert(index, file);
    }

    pub(super) fn remove(&mut self, index: usize) -> MaterialFile {
        self.files.remove(index)
    }

    /// Notes that the files of `written`, a copy of this binder from before, are on the disk now, in this order. Those that
    /// were removed since are in `gone`.
    pub(super) fn saved<'a>(&'a mut self, written: &Self, gone: impl Iterator<Item = &'a mut MaterialFile>) {
        self.saves += 1;
        self.is_own = true;
        let mut places = Places::default();
        let on_disk = |file: &MaterialFile| {
            let saved = Saved { place: places.next(&file.key), content: file.content.clone(), saves: self.saves };
            (file.id, saved)
        };
        let mut saved: HashMap<_, _> = written.files.iter().map(on_disk).collect();
        self.on_disk = Self::snapshot(saved.values());
        for file in self.files.iter_mut().chain(gone) {
            file.saved = saved.remove(&file.id);
            file.update(self.saves);
        }
    }
}
