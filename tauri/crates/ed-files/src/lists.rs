//! `file/tree`, `file/entries` and `file/textures`: the lists of the page (`FileListView.cs`, `FileItemView.cs`).

use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection, SelectMode};
use sb_contract::{AppError, ListRow, ListSource, Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::Value as Json;

use crate::actions;
use crate::contents::Contents;
use crate::tree::{File, FileTree, Origin, Tree};
use crate::views::{FileView, FileViews};

pub(super) fn register(r: &mut Registry) {
    r.list("file/tree", Arc::new(Files));
    r.list("file/entries", Arc::new(Entries));
    r.list("file/textures", Arc::new(Textures));
}

fn args<T: DeserializeOwned>(args: &Json) -> Result<T> {
    serde_json::from_value(args.clone())
        .map_err(|error| AppError::invalid(format!("The arguments of the list: {error}")))
}

fn flag(on: bool) -> String {
    if on {
        "1".to_owned()
    } else {
        String::new()
    }
}

/// Selects rows as the mode says.
fn pick(picked: &mut Vec<u32>, ids: &[u32], mode: SelectMode) {
    match mode {
        SelectMode::Replace => *picked = ids.to_vec(),
        SelectMode::Add => {
            let new: Vec<_> = ids.iter().copied().filter(|id| !picked.contains(id)).collect();
            picked.extend(new);
        }
        SelectMode::Toggle => {
            for id in ids {
                match picked.iter().position(|other| other == id) {
                    Some(at) => _ = picked.remove(at),
                    None => picked.push(*id),
                }
            }
        }
    }
}

/// `{ view, text, exact, own }`: the folders and files. With `own` only the files that the project has. `ext:flver,tpf` and
/// `path:/chr/c2` in the text search for those. Folders are open where a file in them was found.
///
/// Cells: the name, the path, and whether it is a folder. Then of both whether it has a bookmark and whether the file manager
/// can show it, and of a file the key of the name of the editor for it, and the link to it there.
struct Files;

#[derive(Deserialize)]
struct FilesArgs {
    view: u32,
    #[serde(default)]
    text: String,
    #[serde(default)]
    exact: bool,
    #[serde(default)]
    own: bool,
}

enum Wanted {
    Name(Filter),
    Extension(Vec<String>),
    Path(Vec<String>),
}

impl Wanted {
    fn new(text: &str, exact: bool) -> Self {
        let text = text.trim();
        let rest = |start: &str| {
            let given = text.get(..start.len()).filter(|given| given.eq_ignore_ascii_case(start))?;
            let terms = text[given.len()..].split([',', '|']).map(|term| term.trim().to_lowercase());
            Some(terms.filter(|term| !term.is_empty()).collect::<Vec<_>>())
        };
        if let Some(terms) = rest("ext:") {
            return Self::Extension(terms.iter().map(|term| term.trim_start_matches('.').to_owned()).collect());
        }
        match rest("path:") {
            Some(terms) => Self::Path(terms),
            None => Self::Name(Filter::parse(text, exact)),
        }
    }

    fn has_file(&self, file: &File, origin: Origin) -> bool {
        match self {
            Self::Name(filter) => filter.matches(&Candidate::new(&file.name).status(&|| origin.status())),
            Self::Extension(terms) => terms.is_empty() || terms.iter().any(|term| **term == *file.entry.extension),
            Self::Path(terms) => terms.is_empty() || terms.iter().any(|term| file.entry.path.key().contains(term)),
        }
    }

    /// An extension says nothing about a folder.
    fn has_folder(&self, name: &str, path: &str) -> bool {
        match self {
            Self::Name(filter) => filter.matches(&Candidate::new(name)),
            Self::Extension(_) => false,
            Self::Path(terms) => terms.iter().any(|term| path.to_lowercase().contains(term)),
        }
    }
}

struct Search<'a> {
    tree: &'a Tree,
    view: &'a FileView,
    wanted: Wanted,
    /// Something is searched for, or only the files of the project are shown.
    is_filtered: bool,
    own: bool,
    has_text: bool,
}

impl<'a> Search<'a> {
    fn new(project: &'a Project, args: &FilesArgs) -> Result<Self> {
        let has_text = !args.text.trim().is_empty();
        Ok(Self {
            tree: project.parts.get::<FileTree>()?,
            view: project.parts.get::<FileViews>()?.get(args.view)?,
            wanted: Wanted::new(&args.text, args.exact),
            is_filtered: has_text || args.own,
            own: args.own,
            has_text,
        })
    }

    fn passes(&self, file: &File) -> bool {
        let origin = self.tree.origin(file);
        !(self.own && origin == Origin::Game) && (!self.has_text || self.wanted.has_file(file, origin))
    }

    /// Adds what is seen of a folder: its files, and then its folders. True when something was found in it.
    fn add(&self, folder: u32, rows: &mut Vec<u32>, files_last: bool) -> bool {
        let Some(folder) = self.tree.folder(folder) else { return false };
        let before = rows.len();
        let files = |rows: &mut Vec<u32>| {
            let files = folder.files.iter().filter(|id| self.tree.file(**id).is_some_and(|file| self.passes(file)));
            rows.extend(files);
        };
        if !files_last {
            files(rows);
        }
        for id in &folder.folders {
            let Some(inner) = self.tree.folder(*id) else { continue };
            if !self.is_filtered {
                rows.push(*id);
                if self.view.open.contains(id) {
                    self.add(*id, rows, false);
                }
                continue;
            }
            let at = rows.len();
            rows.push(*id);
            // The name of a folder says nothing about whose files are in it
            if !self.add(*id, rows, false) && (self.own || !self.wanted.has_folder(&inner.name, &inner.path)) {
                rows.truncate(at);
            }
        }
        if files_last {
            files(rows);
        }
        rows.len() > before
    }

    fn depth(&self, id: u32) -> u8 {
        self.tree.above(id).len().saturating_sub(1).try_into().unwrap_or(u8::MAX)
    }
}

impl ListSource for Files {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let search = Search::new(project, &args(of)?)?;
        let mut rows = Vec::new();
        // Those beside the folders of the game come after them
        search.add(search.tree.root, &mut rows, true);
        Ok(ListContent { rows, docs: Vec::new() })
    }

    fn rows(&self, project: &Project, of: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let search = Search::new(project, &args(of)?)?;
        let (tree, view) = (search.tree, search.view);
        let row = |id: &u32| {
            if let Some(folder) = tree.folder(*id) {
                let path = format!("{}/", folder.path);
                let cells = vec![
                    folder.name.clone(),
                    folder.path.clone(),
                    flag(true),
                    flag(actions::is_bookmarked(project, &path)),
                    flag(actions::folder_on_disk(project, &folder.path).is_some()),
                ];
                let is_open = view.open.contains(id) || search.is_filtered && !search.nothing_in(*id);
                return Ok(ListRow {
                    depth: search.depth(*id),
                    open: Some(is_open),
                    selected: view.folder == Some(*id),
                    ..ListRow::new(*id, cells)
                });
            }
            let Some(file) = tree.file(*id) else { return Ok(ListRow::gone(*id)) };
            let opens = actions::opens(project, &file.entry)?;
            let (title, link) = opens.map(|opens| (opens.title, opens.link)).unwrap_or_default();
            let cells = vec![
                file.name.clone(),
                file.entry.path.as_str().to_owned(),
                String::new(),
                flag(actions::is_bookmarked(project, file.entry.path.as_str())),
                flag(actions::file_on_disk(project, &file.entry.path).is_some()),
                title,
                link,
            ];
            Ok(ListRow {
                depth: search.depth(*id),
                vanilla: tree.origin(file).status(),
                selected: view.picked.contains(id),
                active: view.file == Some(*id),
                ..ListRow::new(*id, cells)
            })
        };
        ids.iter().map(row).collect()
    }

    /// Folders are selected one at a time and leave the files as they are. Of a range only the files count.
    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let view = args::<FilesArgs>(of)?.view;
        let tree = project.parts.get::<FileTree>()?.clone();
        let folder = selection.active.filter(|id| tree.folder(*id).is_some());
        let files: Vec<_> = selection.ids.iter().copied().filter(|id| tree.file(*id).is_some()).collect();
        let clicked = selection.active.filter(|id| tree.file(*id).is_some()).or(files.last().copied());
        FileViews::update(project, view, |view| {
            if folder.is_some() {
                view.folder = folder;
            }
            if files.is_empty() {
                // A click on the empty space
                if folder.is_none() && selection.mode == SelectMode::Replace {
                    view.picked.clear();
                }
                return;
            }
            pick(&mut view.picked, &files, selection.mode);
            let shown = clicked.filter(|id| view.picked.contains(id));
            // What is shown stays until it is taken out of the selection
            let kept = view.file.filter(|id| view.picked.contains(id));
            view.show(shown.or(kept).or(view.picked.first().copied()).or(view.file), None);
        })
    }
}

impl Search<'_> {
    fn nothing_in(&self, folder: u32) -> bool {
        !self.add(folder, &mut Vec::new(), false)
    }
}

/// `{ view, text, exact }`: what is in the binder that a view shows. Cells: the name, and the key.
struct Entries;

#[derive(Deserialize)]
struct SearchArgs {
    view: u32,
    #[serde(default)]
    text: String,
    #[serde(default)]
    exact: bool,
}

fn shown(project: &Project, view: u32) -> Result<(&FileView, Option<&Contents>)> {
    let view = project.parts.get::<FileViews>()?.get(view)?;
    Ok((view, view.contents()))
}

/// For each entry whether it was found, and whether one in it was.
fn found(contents: &Contents, text: &str, exact: bool) -> Vec<(bool, bool)> {
    let filter = Filter::parse(text, exact);
    let own = contents.entries.iter().map(|entry| (filter.matches(&Candidate::new(&entry.name)), false));
    let mut found: Vec<_> = own.collect();
    for (index, entry) in contents.entries.iter().enumerate().rev() {
        if let (Some(parent), (true, _) | (_, true)) = (entry.parent, found[index]) {
            found[parent].1 = true;
        }
    }
    found
}

/// An entry with others in it is open when the user opened it, or while one of them was found.
fn open_entries(view: &FileView, contents: &Contents, args: &SearchArgs) -> Vec<(bool, bool)> {
    let is_searched = !args.text.trim().is_empty();
    let found = found(contents, &args.text, args.exact);
    let state = |(entry, (own, inner)): (&crate::contents::Entry, (bool, bool))| {
        (own || inner, view.open_entries.contains(&entry.id) || is_searched && inner)
    };
    contents.entries.iter().zip(found).map(state).collect()
}

impl ListSource for Entries {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let args: SearchArgs = args(of)?;
        let (view, Some(contents)) = shown(project, args.view)? else { return Ok(ListContent::default()) };
        let states = open_entries(view, contents, &args);
        let mut is_seen = vec![false; contents.entries.len()];
        let mut rows = Vec::new();
        for (index, entry) in contents.entries.iter().enumerate() {
            let is_in_open = entry.parent.is_none_or(|parent| is_seen[parent] && states[parent].1);
            is_seen[index] = is_in_open && states[index].0;
            if is_seen[index] {
                rows.push(entry.id);
            }
        }
        Ok(ListContent { rows, docs: Vec::new() })
    }

    fn rows(&self, project: &Project, of: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: SearchArgs = args(of)?;
        let (view, contents) = shown(project, args.view)?;
        let states = contents.map(|contents| open_entries(view, contents, &args)).unwrap_or_default();
        let row = |id: &u32| {
            let at = contents.and_then(|contents| {
                let at = contents.entries.iter().position(|entry| entry.id == *id)?;
                Some((at, contents))
            });
            let Some((at, contents)) = at else { return ListRow::gone(*id) };
            let entry = &contents.entries[at];
            ListRow {
                depth: (entry.place.len() - 1) as u8,
                open: entry.has_entries.then(|| states[at].1),
                selected: view.picked_entries.contains(id),
                active: view.entry == Some(*id),
                ..ListRow::new(*id, vec![entry.name.clone(), entry.key.clone()])
            }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let view = args::<SearchArgs>(of)?.view;
        FileViews::update(project, view, |view| {
            pick(&mut view.picked_entries, &selection.ids, selection.mode);
            let clicked = selection.active.or(selection.ids.last().copied());
            let picked = &view.picked_entries;
            view.entry = clicked.or(view.entry).filter(|id| picked.contains(id)).or(picked.last().copied());
            view.texture = None;
        })
    }
}

/// `{ view, text, exact }`: the textures of the shown entry. Without one those of all TPFs in the file. Cells: the name.
struct Textures;

impl ListSource for Textures {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let args: SearchArgs = args(of)?;
        let (view, Some(contents)) = shown(project, args.view)? else { return Ok(ListContent::default()) };
        let filter = Filter::parse(&args.text, args.exact);
        let textures = contents.textures.iter().filter(|texture| view.entry.is_none() || texture.entry == view.entry);
        let found = textures.filter(|texture| filter.matches(&Candidate::new(&texture.name)));
        Ok(ListContent { rows: found.map(|texture| texture.id).collect(), docs: Vec::new() })
    }

    fn rows(&self, project: &Project, of: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let (view, contents) = shown(project, args::<SearchArgs>(of)?.view)?;
        let row = |id: &u32| {
            let Some(texture) = contents.and_then(|contents| contents.texture(*id)) else { return ListRow::gone(*id) };
            let is_shown = view.texture == Some(*id);
            ListRow { selected: is_shown, active: is_shown, ..ListRow::new(*id, vec![texture.name.clone()]) }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let view = args::<SearchArgs>(of)?.view;
        let clicked = selection.active.or(selection.ids.last().copied());
        FileViews::update(project, view, |view| view.texture = clicked)
    }
}
