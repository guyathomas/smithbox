//! All files by folder, and which of them the project has (`FileTree.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_contract::list::VanillaStatus;
use sb_contract::{Part, Project, Result, TaskContext};
use sb_project::project_model::{FileEntry, ProjectModel};
use sb_project::vfs::{ProjectFiles, Text, VfsPath};
use sb_settings::localization::Argument;
use sb_settings::{Localization, Settings};
use serde::Serialize;
use ts_rs::TS;

use crate::views::FileViews;

/// The files that the project's folders can be nested in before a link that leads back is suspected.
const DEEPEST: usize = 32;

/// Shared with the lists; a new one takes its place when files came or went.
#[derive(Debug, Clone, Default)]
pub struct FileTree(Arc<Tree>);

impl Part for FileTree {}

impl std::ops::Deref for FileTree {
    type Target = Tree;

    fn deref(&self) -> &Tree {
        &self.0
    }
}

#[derive(Debug, Clone, Default)]
pub struct Tree {
    pub root: u32,
    folders: HashMap<u32, Folder>,
    files: HashMap<u32, File>,
    /// By path in lower case. That of a folder ends with a slash. A path keeps its id in every tree of the project.
    ids: HashMap<String, u32>,
    /// The files of the project's folder, by path in lower case.
    own: HashSet<String>,
    /// How many files the lists of the project had.
    count: usize,
}

#[derive(Debug, Clone)]
pub struct Folder {
    pub id: u32,
    pub name: String,
    /// `/map/mapstudio`
    pub path: String,
    pub parent: Option<u32>,
    pub folders: Vec<u32>,
    pub files: Vec<u32>,
}

#[derive(Debug, Clone)]
pub struct File {
    pub id: u32,
    pub entry: FileEntry,
    /// As the list has it, without `.dcx`: `c2010.chrbnd`.
    pub name: String,
    pub folder: u32,
}

/// Where a file comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "FileOrigin")]
pub enum Origin {
    Game,
    /// The project's copy replaces that of the game.
    Override,
    ProjectOnly,
}

impl Origin {
    /// Which gives the colour in the list, and what a search for `modified` finds.
    pub fn status(self) -> VanillaStatus {
        match self {
            Self::Game => VanillaStatus::None,
            Self::Override => VanillaStatus::Modified,
            Self::ProjectOnly => VanillaStatus::Added,
        }
    }
}

fn folder_key(path: &str) -> String {
    let key = path.to_lowercase();
    if key.ends_with('/') {
        key
    } else {
        key + "/"
    }
}

/// .NET compares without regard to case by capital letters, which puts `_` after them.
fn order(name: &str) -> String {
    name.to_uppercase()
}

impl Tree {
    /// `old` is the tree before, whose ids stay.
    fn build(files: &[FileEntry], own: HashSet<String>, old: &Self, new_id: impl Fn() -> u32) -> Self {
        let mut tree = Self { own, count: files.len(), ..Self::default() };
        let id_of = |ids: &mut HashMap<String, u32>, key: String| {
            let known = old.ids.get(&key).copied();
            *ids.entry(key).or_insert_with(|| known.unwrap_or_else(&new_id))
        };
        tree.root = id_of(&mut tree.ids, "/".to_owned());
        let root = Folder {
            id: tree.root,
            name: "/".to_owned(),
            path: "/".to_owned(),
            parent: None,
            folders: Vec::new(),
            files: Vec::new(),
        };
        tree.folders.insert(tree.root, root);

        for entry in files {
            // One that only the project had is gone when its file is
            if entry.is_added && !tree.own.contains(entry.path.key()) {
                continue;
            }
            // It can be in several archives. The first one is that of the full detail, if the lists have it
            let id = id_of(&mut tree.ids, entry.path.key().to_owned());
            if tree.files.contains_key(&id) {
                continue;
            }
            let mut current = tree.root;
            let mut path = String::new();
            for part in entry.folder().split('/').filter(|part| !part.is_empty()) {
                path.push('/');
                path.push_str(part);
                let id = id_of(&mut tree.ids, folder_key(&path));
                if let std::collections::hash_map::Entry::Vacant(place) = tree.folders.entry(id) {
                    place.insert(Folder {
                        id,
                        name: part.to_owned(),
                        path: path.clone(),
                        parent: Some(current),
                        folders: Vec::new(),
                        files: Vec::new(),
                    });
                    if let Some(parent) = tree.folders.get_mut(&current) {
                        parent.folders.push(id);
                    }
                }
                current = id;
            }
            let name = match &*entry.extension {
                "" => entry.name.clone(),
                extension => format!("{}.{extension}", entry.name),
            };
            tree.files.insert(id, File { id, entry: entry.clone(), name, folder: current });
            if let Some(folder) = tree.folders.get_mut(&current) {
                folder.files.push(id);
            }
        }

        let names: HashMap<u32, String> =
            tree.folders.values().map(|folder| (folder.id, order(&folder.name))).collect();
        for folder in tree.folders.values_mut() {
            folder.folders.sort_by(|a, b| names[a].cmp(&names[b]));
            folder.files.sort_by_cached_key(|id| order(&tree.files[id].name));
        }
        tree
    }

    pub fn folder(&self, id: u32) -> Option<&Folder> {
        self.folders.get(&id)
    }

    pub fn file(&self, id: u32) -> Option<&File> {
        self.files.get(&id)
    }

    /// `path` can end with a slash and be in any case.
    pub fn find_folder(&self, path: &str) -> Option<&Folder> {
        self.folder(*self.ids.get(&folder_key(path))?)
    }

    pub fn find_file(&self, path: &str) -> Option<&File> {
        self.file(*self.ids.get(&path.to_lowercase())?)
    }

    pub fn files(&self) -> impl Iterator<Item = &File> {
        self.files.values()
    }

    /// The folder's own and those of the folders in it, in the order of the list.
    pub fn files_in(&self, folder: u32) -> Vec<&File> {
        let mut found = Vec::new();
        let mut left = vec![folder];
        while let Some(folder) = left.pop().and_then(|id| self.folder(id)) {
            found.extend(folder.files.iter().filter_map(|id| self.file(*id)));
            left.extend(folder.folders.iter().rev());
        }
        found
    }

    pub fn origin(&self, file: &File) -> Origin {
        match (self.own.contains(file.entry.path.key()), file.entry.is_added) {
            (false, _) => Origin::Game,
            (true, false) => Origin::Override,
            (true, true) => Origin::ProjectOnly,
        }
    }

    /// The folders that have to be open for this one, or this file, to be seen.
    pub fn above(&self, id: u32) -> Vec<u32> {
        let mut next = match self.file(id) {
            Some(file) => Some(file.folder),
            None => self.folder(id).and_then(|folder| folder.parent),
        };
        let mut found = Vec::new();
        while let Some(folder) = next.and_then(|id| self.folder(id)) {
            found.push(folder.id);
            next = folder.parent;
        }
        found
    }
}

/// What the project's folder has, but nothing in folders that begin with a dot, which belong to programs.
fn own_files(files: &ProjectFiles, cx: &TaskContext) -> Result<HashSet<String>> {
    let mut found = HashSet::new();
    let mut left = vec![(VfsPath::root(), 0)];
    while let Some((folder, depth)) = left.pop() {
        cx.check()?;
        let listed = match files.project().list(&folder) {
            Ok(listed) => listed,
            Err(error) => {
                let words = cx.shared().get::<Localization>();
                tracing::error!("{} {error}", words.get("FILE_FileList_Refresh_Scan_Failed"));
                continue;
            }
        };
        for entry in listed {
            // A name that no path can have isn't in the lists either
            let Ok(path) = folder.join(&entry.name) else { continue };
            if !entry.is_folder {
                found.insert(path.key().to_owned());
            } else if depth < DEEPEST && !entry.name.starts_with('.') {
                left.push((path, depth + 1));
            }
        }
    }
    Ok(found)
}

/// Looks which files the project has, and makes the tree again when it has others or the lists got more. With `scan` it first
/// looks for files that aren't in the lists of the project yet, unless the settings say not to.
pub fn update(cx: &TaskContext, scan: bool) -> Result<()> {
    let model = cx.read(|project| Ok(project.parts.get::<ProjectModel>()?.clone()))?;
    let settings = cx.shared().get::<Settings>();
    if scan && settings.project.Project_Scan_Directory_For_Additions {
        let words = cx.shared().get::<Localization>();
        let text: Text = Arc::new(move |key, arguments| {
            let arguments: Vec<_> = arguments.iter().map(|argument| argument as &dyn Argument).collect();
            words.format(key, &arguments)
        });
        let (found, warnings) = model.locator.find_new(&model.files, &settings.project, &text);
        for warning in warnings {
            tracing::warn!("{}", warning.message);
        }
        if !found.is_empty() {
            cx.edit(|project| {
                project.parts.get_mut::<ProjectModel>()?.locator.add(found);
                Ok(())
            })?;
        }
    }
    let own = own_files(&model.files, cx)?;
    let (locator, old) = cx.read(|project| {
        let tree = project.parts.get::<FileTree>().cloned().unwrap_or_default();
        Ok((project.parts.get::<ProjectModel>()?.locator.clone(), tree))
    })?;
    if !scan && !old.folders.is_empty() && old.own == own && old.count == locator.files().len() {
        return Ok(());
    }
    // Making the ids needs the project, but nothing of it is changed by that
    let tree = cx.read(|project| Ok(Tree::build(&best_first(&locator), own, &old, || project.new_id())))?;
    cx.edit(|project| {
        project.parts.insert(FileTree(Arc::new(tree)));
        FileViews::revalidate(project);
        Ok(())
    })
}

/// Every file, with the copy in full detail in place of the first one of its path.
fn best_first(locator: &sb_project::project_model::Locator) -> Vec<FileEntry> {
    locator.files().iter().map(|entry| locator.find(&entry.path).unwrap_or(entry).clone()).collect()
}

/// Notes a file that was just written to the project.
pub fn mark_own(project: &mut Project, path: &VfsPath) -> Result<()> {
    let tree = project.parts.get_mut::<FileTree>()?;
    Arc::make_mut(&mut tree.0).own.insert(path.key().to_owned());
    FileViews::announce(project);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_project::project_model::FileData;

    fn entry(path: &str, archive: &str, is_added: bool) -> FileEntry {
        let path = VfsPath::new(path).unwrap();
        let (name, extension) = path.file_name().split_once('.').map(|(a, b)| (a.to_owned(), b.into())).unwrap();
        FileData { path, name, extension, archive: archive.into(), is_added }.into()
    }

    fn names(tree: &Tree) -> Vec<&str> {
        tree.files_in(tree.root).iter().map(|file| file.entry.path.as_str()).collect()
    }

    #[test]
    fn folders_files_and_ids() {
        let next = std::cell::Cell::new(0);
        let new_id = || {
            next.set(next.get() + 1);
            next.get()
        };
        let files = [
            entry("/map/b.msb", "d0", false),
            entry("/map/A_1.msb", "d0", false),
            entry("/map/ab.msb", "d0", false),
            entry("/map/ab.msb", "d1", false),
            entry("/chr/c1.chrbnd", "d0", false),
            entry("/chr/c9.chrbnd", "mod", true),
            entry("/chr/gone.chrbnd", "mod", true),
            entry("/a.bnk", "d0", false),
        ];
        let own = HashSet::from(["/chr/c1.chrbnd".to_owned(), "/chr/c9.chrbnd".to_owned()]);
        let tree = Tree::build(&files, own.clone(), &Tree::default(), new_id);
        // As .NET sorts them, `_` is after the letters
        assert_eq!(
            names(&tree),
            ["/a.bnk", "/chr/c1.chrbnd", "/chr/c9.chrbnd", "/map/ab.msb", "/map/A_1.msb", "/map/b.msb"]
        );
        let origin = |path: &str| tree.origin(tree.find_file(path).unwrap());
        assert_eq!(origin("/CHR/c1.chrbnd"), Origin::Override);
        assert_eq!(origin("/chr/c9.chrbnd"), Origin::ProjectOnly);
        assert_eq!(origin("/map/b.msb"), Origin::Game);
        let map = tree.find_folder("/Map/").unwrap();
        assert_eq!(tree.above(map.files[0]), [map.id, tree.root]);
        assert_eq!(tree.find_folder("/").unwrap().id, tree.root);

        let again = Tree::build(&files[1..], own, &tree, new_id);
        assert_eq!(again.find_file("/map/ab.msb").unwrap().id, tree.find_file("/map/ab.msb").unwrap().id);
        assert_eq!(again.find_folder("/map").unwrap().id, map.id);
        assert!(again.find_file("/map/b.msb").is_none());
    }
}
