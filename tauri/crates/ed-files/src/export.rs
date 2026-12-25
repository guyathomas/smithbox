//! Files, entries of binders and textures as files in a folder of the user (`FileExporterTool.cs`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use sb_assets::tpf::Texture;
use sb_assets::Tpf;
use sb_containers::{dcx, unwrap_dcx};
use sb_contract::{AppError, Registry, Result, TaskContext};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::names::{is_safe_file_name, to_file_name};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_settings::settings::TextureExportType;
use sb_settings::{Localization, Settings};
use sb_texture::{export as to_file, get_dds_bytes, ExportFormat};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::container::{data_path, file_name, is_header, name_of, read_exact, Kind, Reader, KEY_SEPARATOR};
use crate::contents::Contents;
use crate::tree::FileTree;
use crate::views::FileViews;

/// What of a view to export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "FileExportWhat")]
pub enum What {
    /// The file that is shown.
    File,
    /// All that are selected.
    Files,
    /// The files in the selected folder and those in it.
    Folder,
    /// The entry that is shown.
    Entry,
    Entries,
    Texture,
    /// Every entry of the file, or every texture of a TPF.
    Unpacked,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "FileExportRequest")]
pub struct Request {
    pub view: u32,
    pub what: What,
    /// Another file than the one that is shown, for `What::File`.
    pub path: Option<String>,
}

/// How an export went.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "FileExportReport")]
pub struct Report {
    pub folder: String,
    pub exported: usize,
    /// Those that were there already.
    pub skipped: usize,
    /// One line for each that failed.
    pub failed: Vec<String>,
    /// All of it in a sentence, which is in the log too.
    pub message: String,
}

/// Where files are exported to: the folder of the settings, or else that of the project.
fn target(cx: &TaskContext) -> Result<PathBuf> {
    let folder = cx.shared().get::<Settings>().file_browser.ExtractDirectory.trim().to_owned();
    if !folder.is_empty() {
        return Ok(PathBuf::from(folder));
    }
    cx.read(|project| Ok(project.parts.get::<ProjectModel>()?.files.root().to_owned()))
}

struct Export<'a> {
    cx: &'a TaskContext,
    reader: Reader,
    root: PathBuf,
    overwrite: bool,
    decompress: bool,
    keep_path: bool,
    format: ExportFormat,
    report: Report,
    /// The last file that was written or left as it is.
    last: String,
}

fn export(cx: &TaskContext, Request { view, what, path }: Request) -> Result<Report> {
    let root = target(cx)?;
    let settings = cx.shared().get::<Settings>();
    let settings = &settings.file_browser;
    let reader = cx.read(Reader::new)?;
    let words = reader.words.clone();
    let mut export = Export {
        cx,
        reader,
        report: Report { folder: root.to_string_lossy().into_owned(), ..Report::default() },
        root,
        overwrite: settings.FileBrowser_Export_Overwrite,
        decompress: settings.FileBrowser_Export_Decompress,
        keep_path: settings.FileBrowser_Export_Keep_Container_Path,
        format: export_format(settings.FileBrowser_Export_Texture_Type),
        last: String::new(),
    };
    let done = match what {
        What::File | What::Files | What::Folder => {
            let (paths, folder) = paths(cx, &words, view, what, path.as_deref())?;
            cx.title(words.get("FILE_Tools_File_Exporter_Header"));
            export.files(&paths)?;
            folder.map(|folder| ("FILE_FileExporter_Folder_Export_Complete", Some(folder))).or_else(|| {
                // One file, and maybe the other half of its binder, is told by its name
                (what == What::Files).then_some(("FILE_FileExporter_Selected_Export_Complete", None))
            })
        }
        What::Entry | What::Entries | What::Texture | What::Unpacked => {
            export.of_container(view, what)?;
            None
        }
    };
    let Export { mut report, last, .. } = export;
    let counts = [report.exported, report.skipped, report.failed.len()];
    report.message = match done {
        Some((key, Some(folder))) => words.format(key, &[&folder, &counts[0], &counts[1], &counts[2]]),
        Some((key, None)) => words.format(key, &[&counts[0], &counts[1], &counts[2]]),
        None if report.exported + report.skipped + report.failed.len() > 1 => {
            words.format("FILE_Export_Done", &[&counts[0], &counts[1], &counts[2]])
        }
        None if report.exported == 1 => words.format("FILE_FileExporter_Exported_File", &[&last]),
        None if report.skipped == 1 => words.format("FILE_FileExporter_Skipped_Existing", &[&last]),
        None => report
            .failed
            .first()
            .cloned()
            .unwrap_or_else(|| words.get("FILE_FileExporter_No_Internal_File_Selected").to_owned()),
    };
    if report.failed.is_empty() {
        tracing::info!("{}", report.message);
    } else {
        tracing::error!("{}\n{}", report.message, report.failed.join("\n"));
    }
    Ok(report)
}

/// The files to export, and the name of the folder that they are of.
fn paths(
    cx: &TaskContext,
    words: &Localization,
    view: u32,
    what: What,
    other: Option<&str>,
) -> Result<(Vec<VfsPath>, Option<String>)> {
    let nothing = |key: &str| AppError::refused(words.get(key));
    cx.read(|project| {
        let tree = project.parts.get::<FileTree>()?;
        let view = project.parts.get::<FileViews>()?.get(view)?;
        if what == What::Folder {
            let folder = view.folder.and_then(|id| tree.folder(id));
            let folder = folder.ok_or_else(|| nothing("FILE_FileExporter_No_Folder_Selected"))?;
            let paths: Vec<_> = tree.files_in(folder.id).iter().map(|file| file.entry.path.clone()).collect();
            if paths.is_empty() {
                return Err(nothing_in(words, &folder.name));
            }
            return Ok((paths, Some(folder.name.clone())));
        }
        let ids = match (what, other) {
            (What::File, Some(path)) => tree.find_file(path).map(|file| file.id).into_iter().collect(),
            (What::File, None) => view.file.into_iter().collect(),
            _ => view.picked.clone(),
        };
        let mut paths: Vec<VfsPath> = Vec::new();
        for file in ids.iter().filter_map(|id| tree.file(*id)) {
            let path = &file.entry.path;
            // The names of a split binder are no use without the data
            let data = is_header(path.as_str()).then(|| data_path(path.as_str())).flatten();
            for path in std::iter::once(path.clone()).chain(data.and_then(|path| VfsPath::new(&path).ok())) {
                if !paths.contains(&path) {
                    paths.push(path);
                }
            }
        }
        if paths.is_empty() {
            return Err(nothing("FILE_FileExporter_No_Container_File_Selected"));
        }
        Ok((paths, None))
    })
}

fn nothing_in(words: &Localization, folder: &str) -> AppError {
    AppError::refused(words.format("FILE_FileExporter_Folder_Export_No_Files", &[&folder]))
}

impl Export<'_> {
    fn failed(&mut self, key: &str, name: &str, error: Option<&AppError>) {
        let text = self.reader.words.format(key, &[&name]);
        self.report.failed.push(match error {
            Some(error) => format!("{text} {}", error.message),
            None => text,
        });
    }

    /// Each to its own path in the folder.
    fn files(&mut self, paths: &[VfsPath]) -> Result<()> {
        for (done, path) in paths.iter().enumerate() {
            self.cx.progress(done, paths.len())?;
            self.cx.message(path.as_str());
            // Decompressed the file has another name, and that is the one that may be there
            let relative = path.relative();
            let name = if self.decompress { without_dcx(relative) } else { relative };
            let file = self.root.join(name);
            if file.exists() && !self.overwrite {
                self.skip(&file);
                continue;
            }
            match read_exact(self.reader.files.fs(), path) {
                Ok(data) => {
                    // Some that aren't compressed have the name of one that is
                    self.write(&file, &data)?;
                }
                Err(error) => {
                    self.failed("FILE_FileExporter_Folder_Export_VFS_File_Read_FAIL", path.as_str(), Some(&error));
                }
            }
        }
        Ok(())
    }

    fn skip(&mut self, file: &Path) {
        self.report.skipped += 1;
        self.last = file.to_string_lossy().into_owned();
    }

    fn write(&mut self, file: &Path, data: &[u8]) -> Result<()> {
        self.cx.check()?;
        let written = (|| -> Result<()> {
            let data = match self.decompress && dcx::is_dcx(data) {
                true => unwrap_dcx(data, &self.reader.options)?.0,
                false => data.into(),
            };
            let folder = file.parent().unwrap_or(&self.root);
            std::fs::create_dir_all(folder).map_err(|error| AppError::internal(error.to_string()))?;
            std::fs::write(file, data).map_err(|error| AppError::internal(error.to_string()))
        })();
        let name = file.to_string_lossy().into_owned();
        match written {
            Ok(()) => {
                self.report.exported += 1;
                self.last = name;
            }
            Err(error) => self.failed("FILE_FileExporter_Folder_Export_VFS_File_Write_FAIL", &name, Some(&error)),
        }
        Ok(())
    }

    /// What is in the file that is shown.
    fn of_container(&mut self, view: u32, what: What) -> Result<()> {
        let words = self.reader.words.clone();
        let nothing = |key: &str| AppError::refused(words.get(key));
        let (path, contents, wanted, texture) = self.cx.read(|project| {
            let view = project.parts.get::<FileViews>()?.get(view)?;
            let file = view.file.and_then(|id| project.parts.get::<FileTree>().ok()?.file(id));
            let file = file.ok_or_else(|| nothing("FILE_FileExporter_No_Container_File_Selected"))?;
            let contents = view.contents().cloned().unwrap_or_default();
            let wanted =
                if what == What::Entry { view.entry.iter().copied().collect() } else { view.picked_entries.clone() };
            Ok((file.entry.path.clone(), contents, wanted, view.texture))
        })?;
        let container = self.reader.open(&path);
        let container = container.map_err(|error| self.reader.failed_with(path.as_str(), &error))?;
        let not_one = || AppError::refused(words.format("FILE_FileExporter_Not_A_Container", &[&path.as_str()]));
        let container = container.ok_or_else(not_one)?;
        match what {
            What::Texture => {
                let texture = texture.and_then(|id| contents.texture(id));
                let texture = texture.ok_or_else(|| nothing("FILE_FileExporter_No_Texture_Selected"))?;
                let entry = texture.entry.and_then(|id| contents.entry(id));
                let tpf = self.reader.tpf_at(&container, entry.map(|entry| &*entry.place))?;
                let missing = || words.format("FILE_FileExporter_Texture_Not_Found", &[&texture.name]);
                let found = tpf.textures.get(texture.index).ok_or_else(|| AppError::not_found(missing()))?;
                let folder = self.folder_for(&path, entry.map(|entry| &*entry.key));
                self.texture(&folder.join(safe_name(file_name(&found.name))), &tpf, found)
            }
            What::Unpacked => {
                let folder = container_folder(&self.root, &path);
                let mut names = Names::default();
                match &container.kind {
                    Kind::Tpf(tpf) => {
                        for (done, texture) in tpf.textures.iter().enumerate() {
                            self.cx.progress(done, tpf.textures.len())?;
                            let name = names.next(&texture.name);
                            self.texture(&folder.join(name), tpf, texture)?;
                        }
                    }
                    Kind::Binder(binder) => {
                        let entries = binder.entries();
                        for (done, entry) in entries.iter().enumerate() {
                            self.cx.progress(done, entries.len())?;
                            let name = names.next(name_of(entry));
                            match binder.data(entry) {
                                Ok(data) => self.entry(&folder, &name, &data)?,
                                Err(error) => self.failed("FILE_Data_Failed_Read_File", &name, Some(&error)),
                            }
                        }
                    }
                }
                Ok(())
            }
            _ => {
                let entries: Vec<_> = wanted.iter().filter_map(|id| contents.entry(*id)).collect();
                if entries.is_empty() {
                    return Err(nothing("FILE_FileExporter_No_Internal_File_Selected"));
                }
                for (done, entry) in entries.iter().enumerate() {
                    self.cx.progress(done, entries.len())?;
                    let folder = self.folder_for(&path, Some(&entry.key));
                    let name = self.name_among(&contents, entry);
                    match self.reader.entry_at(&container, &entry.place) {
                        Ok(data) => self.entry(&folder, &name, &data)?,
                        Err(error) => self.failed("FILE_Data_Failed_Read_File", &entry.key, Some(&error)),
                    }
                }
                Ok(())
            }
        }
    }

    /// The name for an entry, with a number when one before it has the same key.
    fn name_among(&self, contents: &Contents, entry: &crate::contents::Entry) -> String {
        let same: Vec<_> = contents.entries.iter().filter(|other| other.key == entry.key).collect();
        let before = same.iter().position(|other| other.id == entry.id).unwrap_or_default();
        with_number(&safe_name(file_name(&entry.name)), before)
    }

    /// The folder for what is in a container: with the setting for it one with the name of the container and one for each binder
    /// inside of it.
    fn folder_for(&self, path: &VfsPath, key: Option<&str>) -> PathBuf {
        if !self.keep_path {
            return self.root.clone();
        }
        let mut folder = container_folder(&self.root, path);
        if let Some((above, _)) = key.and_then(|key| key.rsplit_once(KEY_SEPARATOR)) {
            for binder in above.split(KEY_SEPARATOR) {
                folder.push(folder_name(binder));
            }
        }
        folder
    }

    fn entry(&mut self, folder: &Path, name: &str, data: &[u8]) -> Result<()> {
        if data.is_empty() {
            self.failed("FILE_FileExporter_Empty_File", name, None);
            return Ok(());
        }
        let name = if self.decompress && dcx::is_dcx(data) { without_dcx(name) } else { name };
        let file = folder.join(name);
        if file.exists() && !self.overwrite {
            self.skip(&file);
            return Ok(());
        }
        self.write(&file, data)
    }

    /// `file` has no extension yet.
    fn texture(&mut self, file: &Path, tpf: &Tpf, texture: &Texture) -> Result<()> {
        // Names of textures can have dots
        let mut file = file.as_os_str().to_owned();
        file.push(self.format.extension());
        let file = PathBuf::from(file);
        if file.exists() && !self.overwrite {
            self.skip(&file);
            return Ok(());
        }
        let data = get_dds_bytes(Some(tpf), texture).map_err(AppError::from);
        let data = data.and_then(|dds| match dds.is_empty() {
            true => Err(AppError::invalid(self.reader.words.format("FILE_FileExporter_Empty_File", &[&texture.name]))),
            false => to_file(&dds, self.format).map_err(|error| AppError::invalid(error.0)),
        });
        match data {
            Ok(data) => self.write(&file, &data),
            Err(error) => {
                self.failed(
                    "FILE_FileExporter_Folder_Export_VFS_File_Write_FAIL",
                    &file.to_string_lossy(),
                    Some(&error),
                );
                Ok(())
            }
        }
    }
}

fn without_dcx(name: &str) -> &str {
    let end = name.len().saturating_sub(".dcx".len());
    match name.get(end..) {
        Some(extension) if extension.eq_ignore_ascii_case(".dcx") => &name[..end],
        _ => name,
    }
}

/// `chr/c0000-chrbnd-dcx` for `/chr/c0000.chrbnd.dcx`.
fn container_folder(root: &Path, path: &VfsPath) -> PathBuf {
    root.join(path.parent().relative()).join(folder_name(path.file_name()))
}

fn folder_name(name: &str) -> String {
    safe_name(&file_name(name).replace('.', "-"))
}

/// A name for a file that stays in its folder.
fn safe_name(name: &str) -> String {
    let name = to_file_name(name);
    if is_safe_file_name(&name) && !name.trim().is_empty() {
        name
    } else {
        format!("_{name}")
    }
}

/// The names that files of one export have, in lower case.
#[derive(Default)]
struct Names(HashSet<String>);

impl Names {
    /// The name, with a number before its extension when a file before it has the same.
    fn next(&mut self, name: &str) -> String {
        let name = safe_name(file_name(name));
        let mut all = (0..).map(|number| with_number(&name, number));
        all.find(|name| self.0.insert(to_lower_invariant(name))).unwrap_or_default()
    }
}

fn with_number(name: &str, number: usize) -> String {
    match name.find('.').filter(|at| *at > 0) {
        _ if number == 0 => name.to_owned(),
        Some(at) => format!("{}_{number}{}", &name[..at], &name[at..]),
        None => format!("{name}_{number}"),
    }
}

fn export_format(kind: TextureExportType) -> ExportFormat {
    match kind {
        TextureExportType::PNG => ExportFormat::Png,
        TextureExportType::BMP => ExportFormat::Bmp,
        TextureExportType::TGA => ExportFormat::Tga,
        TextureExportType::TIFF => ExportFormat::Tiff,
        TextureExportType::JPEG => ExportFormat::Jpeg,
        TextureExportType::WEBP => ExportFormat::Webp,
        _ => ExportFormat::Dds,
    }
}

pub fn register(r: &mut Registry) {
    r.task("file/export", |cx, request: Request| export(&cx, request));
    r.task("file/export/folder", |cx, (): ()| Ok(target(&cx)?.to_string_lossy().into_owned()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        let names = ["a.flver", "b.flver", r"N:\c\A.flver", "a.flver", "x", "x", "..", "con.txt"];
        let mut taken = Names::default();
        let all: Vec<_> = names.iter().map(|name| taken.next(name)).collect();
        assert_eq!(all, ["a.flver", "b.flver", "A_1.flver", "a_2.flver", "x", "x_1", "_..", "_con.txt"]);
        assert_eq!(without_dcx("a/b.bnd.DCX"), "a/b.bnd");
        assert_eq!(without_dcx("dcx"), "dcx");
        let path = VfsPath::new("/chr/c0000.chrbnd.dcx").unwrap();
        assert_eq!(container_folder(Path::new("out"), &path), Path::new("out/chr/c0000-chrbnd-dcx"));
    }
}
