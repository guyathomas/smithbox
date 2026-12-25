//! Bookmarks, the editor for a file, copying a file of the game to the project, and showing one in the file manager
//! (`FileBookmarks.cs`, `FileActions.cs`).

use std::path::PathBuf;

use sb_contract::services::platform::Platform;
use sb_contract::{AppError, Availability, Part, Project, Registry, Result, TaskContext};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::{available, FileEntry, ProjectModel};
use sb_project::vfs::{ProjectFiles, Source, VfsPath, WriteOptions};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::container::try_read_exact;
use crate::tree::mark_own;
use crate::views::FileViews;

const BOOKMARKS: &str = "/.smithbox/FileBrowserBookmarks.txt";

/// The paths of the bookmarks, in the order they were made. That of a folder ends with a slash. The C# program uses the same
/// file.
#[derive(Debug, Clone, Default)]
pub struct Bookmarks(Vec<String>);

impl Part for Bookmarks {}

fn is_same(a: &str, b: &str) -> bool {
    to_lower_invariant(a) == to_lower_invariant(b)
}

impl Bookmarks {
    /// None when the file can't be read, which is in the log.
    pub fn load(cx: &TaskContext) -> Result<Self> {
        let files = cx.read(|project| Ok(project.parts.get::<ProjectModel>()?.files.clone()))?;
        let mut found = Self::default();
        match files.project().try_read(&VfsPath::new(BOOKMARKS)?) {
            Ok(None) => {}
            Ok(Some(data)) => {
                for line in String::from_utf8_lossy(&data).trim_start_matches('\u{feff}').lines() {
                    let line = line.trim();
                    if !line.is_empty() && !found.has(line) {
                        found.0.push(line.to_owned());
                    }
                }
            }
            Err(error) => {
                let words = cx.shared().get::<Localization>();
                tracing::error!("{} {error}", words.format("FILE_Bookmarks_Load_Failed", &[&BOOKMARKS]));
            }
        }
        Ok(found)
    }

    fn has(&self, path: &str) -> bool {
        self.0.iter().any(|other| is_same(other, path))
    }
}

pub(crate) fn is_bookmarked(project: &Project, path: &str) -> bool {
    project.parts.get::<Bookmarks>().is_ok_and(|bookmarks| bookmarks.has(path))
}

/// Adds the path to the bookmarks, or removes it.
fn toggle_bookmark(cx: &TaskContext, path: &str) -> Result<()> {
    let (files, lines) = cx.edit(|project| {
        let files = project.parts.get::<ProjectModel>()?.files.clone();
        let Bookmarks(paths) = project.parts.get_mut::<Bookmarks>()?;
        match paths.iter().position(|other| is_same(other, path)) {
            Some(at) => _ = paths.remove(at),
            None => paths.push(path.to_owned()),
        }
        let lines: String = paths.iter().map(|path| format!("{path}\r\n")).collect();
        FileViews::announce(project);
        Ok((files, lines))
    })?;
    files.write(&VfsPath::new(BOOKMARKS)?, lines.as_bytes(), &WriteOptions::NO_COPIES).map_err(|error| {
        let words = cx.shared().get::<Localization>();
        AppError { message: words.format("FILE_Bookmarks_Save_Failed", &[&BOOKMARKS]), ..error.clone() }
            .with_details(error.message)
    })
}

/// An editor that can show a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "FileOpens")]
pub struct Opens {
    /// The key of the editor's name.
    pub title: String,
    /// The link to the file. That of the Texture Editor ends with a slash, after which the name of a texture can come.
    pub link: String,
}

/// `None` when no editor of the project is for this file.
pub(crate) fn opens(project: &Project, entry: &FileEntry) -> Result<Option<Opens>> {
    let name = &entry.name;
    let path = entry.path.as_str();
    let (editor, title, link) = match &*entry.extension {
        "msb" => ("map", "Map", format!("map/load/{name}")),
        "flver" | "chrbnd" | "objbnd" | "partsbnd" | "geombnd" | "mapbnd" => {
            ("model", "Model", format!("model/load/{name}"))
        }
        "tpf" | "tpfbhd" | "texbnd" => ("texture", "Texture", format!("texture/view/{name}/")),
        "gparam" => ("gparam", "Gparam", format!("gparam/view/{name}")),
        // The slashes would split the link. The events of FMOD open the bank with their sounds
        "bnk" | "fsb" => ("sound", "Sound", format!("sound/select/{}", path.replace('/', "|"))),
        "fev" => {
            ("sound", "Sound", format!("sound/select/{}.fsb", path[..path.len() - ".fev".len()].replace('/', "|")))
        }
        _ => return Ok(None),
    };
    let descriptor = &project.parts.get::<ProjectModel>()?.descriptor;
    let is_there = available(editor, descriptor) == Availability::Available && project.shared.editor(editor).is_some();
    Ok(is_there.then(|| Opens { title: format!("FILE_Actions_Editor_{title}"), link }))
}

/// The copy of a file that isn't in an archive, that of the project before the game's.
pub(crate) fn file_on_disk(project: &Project, path: &VfsPath) -> Option<PathBuf> {
    let files = &project.parts.get::<ProjectModel>().ok()?.files;
    let found = files.project().source(path).or_else(|| files.game_folder().source(path));
    found.and_then(|source| match source {
        Source::Project(file) | Source::GameFolder(file) => Some(file),
        Source::Archive(_) => None,
    })
}

/// A folder, that of the project before the game's.
pub(crate) fn folder_on_disk(project: &Project, path: &str) -> Option<PathBuf> {
    let model = project.parts.get::<ProjectModel>().ok()?;
    let relative = path.trim_matches('/');
    let roots = [model.files.root().to_owned(), PathBuf::from(&model.descriptor.data_path)];
    roots.into_iter().map(|root| root.join(relative)).find(|folder| folder.is_dir())
}

fn show_on_disk(cx: &TaskContext, path: &str) -> Result<()> {
    let platform = cx.shared().service::<dyn Platform>();
    let platform = platform.ok_or_else(|| AppError::unsupported("This isn't available here"))?;
    let is_folder = path.ends_with('/');
    let found = cx.read(|project| {
        Ok(match is_folder {
            true => folder_on_disk(project, path),
            false => file_on_disk(project, &VfsPath::new(path)?),
        })
    })?;
    match found {
        Some(folder) if is_folder => platform.open_folder(&folder.to_string_lossy()),
        Some(file) => platform.reveal_file(&file.to_string_lossy()),
        None => {
            let words = cx.shared().get::<Localization>();
            Err(AppError::not_found(words.format("FILE_Actions_Show_In_Explorer_Missing", &[&path])))
        }
    }
}

/// Copies the game's file into the project. One that is there stays.
fn copy_to_project(cx: &TaskContext, path: &str) -> Result<()> {
    let path = VfsPath::new(path)?;
    let words = cx.shared().get::<Localization>();
    let say = |key: &str| words.format(key, &[&path.as_str()]);
    let files: ProjectFiles = cx.read(|project| Ok(project.parts.get::<ProjectModel>()?.files.clone()))?;
    if files.project().exists(&path) {
        return Err(AppError::refused(say("FILE_Actions_Copy_To_Project_Exists")));
    }
    let data = try_read_exact(files.vanilla(), &path)?;
    let data = data.ok_or_else(|| AppError::not_found(say("FILE_Actions_Copy_To_Project_Not_Found")))?;
    cx.check()?;
    files.write(&path, &data, &WriteOptions::NO_COPIES).map_err(|error| {
        AppError { message: say("FILE_Actions_Copy_To_Project_Failed"), ..error.clone() }.with_details(error.message)
    })?;
    cx.uncancellable().edit(|project| {
        mark_own(project, &path)?;
        // What is shown is now read from there
        FileViews::read_again(project, &path);
        Ok(())
    })?;
    tracing::info!("{}", say("FILE_Actions_Copy_To_Project_Done"));
    Ok(())
}

/// Goes to a bookmark. One that is gone is in the log.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "GoToBookmark")]
pub struct GoToBookmark {
    pub view: u32,
    pub path: String,
}

pub fn register(r: &mut Registry) {
    r.query("file/bookmarks", |project, (): ()| Ok(project.parts.get::<Bookmarks>()?.0.clone()));
    r.task("file/bookmark/toggle", |cx, path: String| toggle_bookmark(&cx, &path));
    r.edit("file/bookmark/go", |project, GoToBookmark { view, path }: GoToBookmark| {
        if !FileViews::go(project, view, &path, None)? {
            let words = project.shared.get::<Localization>();
            tracing::info!("{}", words.format("FILE_Bookmarks_Missing", &[&path]));
        }
        Ok(())
    });
    r.task("file/copy-to-project", |cx, path: String| copy_to_project(&cx, &path));
    r.task("file/show-on-disk", |cx, path: String| show_on_disk(&cx, &path));
    // The folders that the File menu opens
    r.query("file/roots", |project, (): ()| {
        let model = project.parts.get::<ProjectModel>()?;
        let root = model.files.root().to_string_lossy().into_owned();
        Ok(FileRoots { game: model.descriptor.data_path.clone(), project: root })
    });
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct FileRoots {
    pub game: String,
    pub project: String,
}
