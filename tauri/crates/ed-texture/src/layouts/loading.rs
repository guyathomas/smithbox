//! Reading the layouts (`ShoeboxLayoutContainer.Setup`, `SetupLayoutsDirectly`).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use sb_contract::{AppError, DocId, InFile, Project, ProjectType, Result, TaskContext};
use sb_edit::{DocKey, Edit, UnsavedRule};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::{FileEntry, FileKind, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_settings::Assets;

use super::bank::{LayoutBank, LayoutContainer, SavedBinder};
use super::edit::CellSelection;
use super::layout::{sheet_of, Layout, LayoutSource};
use super::PROJECT_KEY;
use crate::bank::{Reader, TextureBank, EDITOR};

const EXTENSION: &str = ".layout";

/// Whether a file is a layout, going by its name as C# does.
pub(super) fn is_layout(name: &str) -> bool {
    name.contains(EXTENSION)
}

/// Where the project keeps its own layouts for the games that have them in files.
pub fn project_folder(game: ProjectType) -> Result<VfsPath> {
    VfsPath::new(&format!("/.smithbox/Assets/PARAM/{}/Icon Layouts", game.folder()))
}

/// Whether the layouts of the game come with Smithbox, because its files have none.
pub(crate) fn is_bundled(game: ProjectType) -> bool {
    matches!(game, ProjectType::DS3 | ProjectType::BB)
}

/// The layouts of a binder, or without an entry those of Smithbox and the project.
type ReadContainer = (Option<FileEntry>, Vec<Layout>, SavedBinder);

/// Reads all layouts. Those that can't be read are in the log.
fn read(cx: &TaskContext) -> Result<Vec<ReadContainer>> {
    let (reader, entries, game) = cx.read(|project| {
        let model = project.parts.get::<ProjectModel>()?;
        let entries = model.locator.list(FileKind::Shoeboxes).to_vec();
        Ok((Reader::new(project)?, entries, model.descriptor.project_type))
    })?;
    let read = |entry: FileEntry| {
        cx.check()?;
        let (layouts, binder) = read_binder(&reader, &entry).unwrap_or_else(|error| {
            log(&reader, &entry.name, &error);
            Default::default()
        });
        Ok((Some(entry), layouts, binder))
    };
    let mut read = entries.into_par_iter().map(read).collect::<Result<Vec<_>>>()?;
    if is_bundled(game) {
        read.push((None, read_files(&reader, game)?, SavedBinder::default()));
    }
    Ok(read)
}

/// The layouts as they are in the files, for who only looks at them: they are no documents and have no ids.
pub(crate) fn read_only(cx: &TaskContext) -> Result<Vec<LayoutContainer>> {
    let container = |(entry, layouts, binder)| {
        let (doc, saved) = (DocId(0), HashMap::new());
        LayoutContainer { doc, entry, layouts, saved, binder }
    };
    Ok(read(cx)?.into_iter().map(container).collect())
}

pub(super) fn load(cx: &TaskContext) -> Result<()> {
    let read = read(cx)?;
    cx.edit(|project| {
        // Unloaded meanwhile
        if !project.parts.contains::<TextureBank>() {
            return Ok(());
        }
        unload(project)?;
        let mut bank = LayoutBank::default();
        for (entry, mut layouts, binder) in read {
            let path = entry.as_ref().map_or("Icon Layouts", |entry| entry.path.as_str());
            let doc = project.open_doc(DocKey::new(EDITOR, path), UnsavedRule::Differs)?;
            let mut ids = project.ids(layouts.iter().map(|layout| layout.document.count() as u32).sum());
            layouts.iter_mut().for_each(|layout| layout.document.number(&mut ids));
            let saved: HashMap<_, _> = layouts.iter().map(|layout| (layout.key.clone(), layout.bytes())).collect();
            bank.containers.push(LayoutContainer { doc, entry, layouts, saved, binder });
        }
        project.parts.insert(bank);
        project.parts.insert(CellSelection::default());
        Ok(())
    })
}

pub(super) fn unload(project: &mut Project) -> Result<()> {
    let bank = project.parts.get::<LayoutBank>();
    let docs: Vec<_> = bank.into_iter().flat_map(LayoutBank::containers).map(|container| container.doc).collect();
    docs.into_iter().try_for_each(|doc| project.close_doc(doc).map(drop))?;
    project.parts.remove::<LayoutBank>();
    project.parts.remove::<CellSelection>();
    Ok(())
}

fn log(reader: &Reader, name: &str, error: &AppError) {
    tracing::error!("{} {error}", reader.words.format("REND_Shoebox_Layout_Load_Failed", &[&name]));
}

/// The first of each name.
fn add(layouts: &mut Vec<Layout>, reader: &Reader, key: String, source: LayoutSource, bytes: Vec<u8>) {
    if layouts.iter().any(|layout| layout.key == key) {
        return;
    }
    match Layout::read(key.clone(), source, bytes) {
        Ok(layout) => layouts.push(layout),
        Err(error) => log(reader, &key, &error),
    }
}

fn read_binder(reader: &Reader, entry: &FileEntry) -> Result<(Vec<Layout>, SavedBinder)> {
    let project_bytes = reader.files.project().try_read(&entry.path)?;
    let (mut binder, _) = match &project_bytes {
        Some(bytes) => reader.single_binder(bytes)?,
        None => reader.binder(reader.files.fs(), &entry.path)?,
    };
    let has_ids = binder.has_ids();
    let mut member_ids = HashMap::new();
    let mut layouts = Vec::new();
    for file in std::mem::take(binder.files_mut()) {
        let name = file.name.unwrap_or_default();
        if is_layout(&name) {
            if has_ids {
                member_ids.entry(name.clone()).or_insert(file.id);
            }
            add(&mut layouts, reader, name, LayoutSource::Binder, file.bytes);
        }
    }
    Ok((layouts, SavedBinder { member_ids, project_bytes }))
}

/// The project's layouts, and those of Smithbox for the other sheets.
fn read_files(reader: &Reader, game: ProjectType) -> Result<Vec<Layout>> {
    let mut layouts = Vec::new();
    let folder = project_folder(game)?;
    // There is no such folder in most projects
    for entry in reader.files.project().list(&folder).unwrap_or_default() {
        let path = folder.join(&entry.name)?;
        if entry.is_folder || !path.has_extension(&EXTENSION[1..]) {
            continue;
        }
        match reader.files.project().read(&path) {
            Ok(data) => {
                add(&mut layouts, reader, format!("{PROJECT_KEY}{}", entry.name), LayoutSource::Project, data.to_vec());
            }
            Err(error) => log(reader, path.as_str(), &error),
        }
    }

    let sheets = |layout: &Layout| -> Vec<String> {
        layout.atlases().map(|atlas| to_lower_invariant(&sheet_of(atlas))).collect()
    };
    let own: HashSet<_> = layouts.iter().flat_map(sheets).collect();
    let mut bundled = Vec::new();
    for path in bundled_files(game)? {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match std::fs::read(&path).in_file(&path) {
            Ok(data) => add(&mut bundled, reader, name, LayoutSource::File(path), data),
            Err(error) => log(reader, &name, &error),
        }
    }
    bundled.retain(|layout| !sheets(layout).iter().any(|sheet| own.contains(sheet)));
    layouts.extend(bundled);
    Ok(layouts)
}

/// By name, which is the order that Windows gives C#.
pub(crate) fn bundled_files(game: ProjectType) -> Result<Vec<PathBuf>> {
    let folder = Assets::path(&format!("PARAM/{}/Icon Layouts", game.folder()));
    let entries = std::fs::read_dir(&folder).in_file(&folder)?;
    let paths = entries.filter_map(|entry| Some(entry.ok()?.path()));
    let is_wanted = |path: &Path| path.file_name().is_some_and(|name| is_layout(&name.to_string_lossy()));
    let mut paths: Vec<_> = paths.filter(|path| is_wanted(path)).collect();
    paths.sort();
    Ok(paths)
}
