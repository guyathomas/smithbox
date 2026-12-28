//! Source files for the editor merges. A project contributes only its own folder. Paths in the
//! source can only be copied to a project if their location relative to a mod root is known.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sb_contract::{AppError, InFile, Result, TaskContext};
use sb_project::vfs::{FileSystem, ProjectFiles, VfsPath};

use super::{mod_folder, other_project, MergeFrom};

#[derive(Clone)]
enum Origin {
    Loose(PathBuf),
    Folder(ProjectFiles),
}

pub struct Source {
    pub name: String,
    pub paths: Vec<VfsPath>,
    origin: Origin,
}

fn scan(
    cx: &TaskContext,
    fs: &dyn FileSystem,
    roots: &[&str],
    takes: &impl Fn(&VfsPath) -> bool,
) -> Result<Vec<VfsPath>> {
    let mut pending = roots.iter().map(|root| VfsPath::new(root)).collect::<Result<Vec<_>>>()?;
    let mut paths = Vec::new();
    while let Some(folder) = pending.pop() {
        cx.check()?;
        for item in fs.list(&folder)? {
            let path = folder.join(&item.name)?;
            if item.is_folder {
                pending.push(path);
            } else if takes(&path) {
                paths.push(path);
            }
        }
    }
    paths.sort_by_cached_key(|path| (path.parts().count(), path.key().to_owned()));
    paths.dedup();
    Ok(paths)
}

impl Source {
    pub fn read(cx: &TaskContext, from: &MergeFrom, roots: &[&str], takes: impl Fn(&VfsPath) -> bool) -> Result<Self> {
        let (name, files) = match from {
            MergeFrom::Project { guid } => {
                let model = other_project(cx, guid)?;
                (model.descriptor.project_name.clone(), model.files)
            }
            MergeFrom::Folder { path } => {
                let path = Path::new(path.trim().trim_matches('"'));
                let text = crate::app_host::text(cx.shared());
                let matches = |files: &ProjectFiles| {
                    scan(cx, files.project(), roots, &takes).is_ok_and(|files| !files.is_empty())
                };
                let selected = mod_folder(path, &text, matches)?;
                cx.check()?;
                let (root, files) =
                    selected.ok_or_else(|| AppError::not_found("No matching files in the mod folder"))?;
                (root.display().to_string(), files)
            }
            MergeFrom::File { path } => {
                let path = Path::new(path.trim().trim_matches('"'));
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .ok_or_else(|| AppError::invalid("Missing file name"))?;
                let file = VfsPath::new(name)?;
                if !takes(&file) {
                    return Err(AppError::invalid(format!("Unsupported file: {name}")));
                }
                return Ok(Self {
                    name: name.to_owned(),
                    paths: vec![file],
                    origin: Origin::Loose(path.to_path_buf()),
                });
            }
        };
        let paths = scan(cx, files.project(), roots, &takes)?;
        if paths.is_empty() {
            return Err(AppError::not_found(format!("No matching files in {name}")));
        }
        Ok(Self { name, paths, origin: Origin::Folder(files) })
    }

    /// All loose files in an explicitly selected folder. Unlike a mod search, never
    /// consider an ancestor or assume game-relative paths for exported files.
    pub fn loose_folder(cx: &TaskContext, folder: &Path, takes: impl Fn(&VfsPath) -> bool) -> Result<Self> {
        let text = crate::app_host::text(cx.shared());
        let (path, files) = mod_folder(folder, &text, |_| true)?
            .ok_or_else(|| AppError::not_found("The selected folder is unavailable"))?;
        let paths = scan(cx, files.project(), &["/"], &takes)?;
        if paths.is_empty() {
            return Err(AppError::not_found("No matching files in the selected folder"));
        }
        Ok(Self { name: path.display().to_string(), paths, origin: Origin::Folder(files) })
    }

    /// Some formats read neighbouring files, e.g. the split anibnds of a character.
    /// Always use the project-only layer. The selected project's game isn't part of its mod.
    pub fn folder_files(&self, cx: &TaskContext) -> Result<ProjectFiles> {
        match &self.origin {
            Origin::Folder(files) => Ok(files.clone()),
            Origin::Loose(file) => {
                let path = file.canonicalize().in_file(file)?;
                let folder = path.parent().ok_or_else(|| AppError::invalid("The selected file has no folder"))?;
                let text = crate::app_host::text(cx.shared());
                mod_folder(folder, &text, |_| true)?
                    .map(|(_, files)| files)
                    .ok_or_else(|| AppError::not_found("The selected folder is unavailable"))
            }
        }
    }

    pub fn relative(&self) -> bool {
        matches!(self.origin, Origin::Folder(_))
    }

    pub fn bytes(&self, path: &VfsPath) -> Result<Arc<[u8]>> {
        match &self.origin {
            Origin::Loose(file) => Ok(std::fs::read(file).in_file(file)?.into()),
            Origin::Folder(files) => files.project().read(path),
        }
    }
}

/// The name and extension without the folder or final DCX extension, also for binder entries.
pub fn parts(path: &str) -> (&str, &str) {
    let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
    let name = name.rsplit_once('.').filter(|(_, ext)| ext.eq_ignore_ascii_case("dcx")).map_or(name, |(name, _)| name);
    name.rsplit_once('.').unwrap_or((name, ""))
}
