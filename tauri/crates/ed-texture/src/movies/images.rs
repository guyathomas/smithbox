//! Where the images of a movie are (`MovieImages.cs`). A movie only has their names. The game looks for a cell with that name in
//! the layouts beside the menus' TPFs, and for the others here, as DS3 and BB have no such layouts, for a texture. What isn't
//! saved yet counts too.

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use rayon::prelude::*;
use sb_assets::Tpf;
use sb_contract::{AppError, Bytes, Part, Project, Result, TaskContext};
use sb_project::project_model::{FileEntry, FileKind, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_texture::{get_info, part_to_rgba8};
use serde::Serialize;
use ts_rs::TS;

use super::config::MovieConfiguration;
use crate::bank::{Reader, TextureBank};
use crate::layouts::bank::{tpf_of, LayoutBank};
use crate::layouts::layout::{cells_of, rect_of, sheet_of};
use crate::pictures::viewer::{failed, with_head, LARGEST_PART};
use crate::pictures::Pictures;
use crate::transfer::CellRect;

/// How many bytes of TPFs that aren't open in the editor stay in memory.
const KEPT: usize = 512 << 20;

/// What was found out about the images, until something changes.
#[derive(Debug, Default)]
pub struct MovieImages {
    /// How often it was forgotten.
    reloads: u32,
    /// With the version of the layouts it was made from.
    cells: Mutex<Option<(u32, Arc<Cells>)>>,
    files: Arc<Mutex<Files>>,
}

impl Part for MovieImages {}

/// The files that aren't open in the editor, as they were when they were read first.
#[derive(Debug, Default)]
struct Files {
    /// The one used last is at the end.
    tpfs: Vec<(VfsPath, Arc<Tpf>)>,
    /// The textures of each that was read, also when that isn't kept. A file that can't be read has none.
    textures: HashMap<VfsPath, Arc<Vec<String>>>,
}

/// By the stems of their names.
type Cells = HashMap<String, CellOf>;

#[derive(Debug, Clone)]
struct CellOf {
    tpf: VfsPath,
    sheet: String,
    rect: CellRect,
    name: String,
    /// The name of the layout's file.
    layout: String,
}

const EXTENSIONS: [&str; 8] = [".tga", ".tif", ".tiff", ".png", ".dds", ".psd", ".bmp", ".jpg"];

/// The name without its folder and extensions, in its own case. All extensions of images go: `MENU_Clock.tif.tga` is `MENU_Clock`.
pub fn without_extensions(name: &str) -> &str {
    let mut file = name.rfind(['/', '\\']).map_or(name, |at| &name[at + 1..]);
    loop {
        let ends = |extension: &&&str| {
            let start = file.len().checked_sub(extension.len()).filter(|start| *start > 0);
            start.is_some_and(|at| file.is_char_boundary(at) && file[at..].eq_ignore_ascii_case(extension))
        };
        let Some(extension) = EXTENSIONS.iter().find(ends) else { return file };
        file = &file[..file.len() - extension.len()];
    }
}

/// What an image is found by.
pub fn stem(name: &str) -> String {
    without_extensions(name).to_lowercase()
}

/// An image that was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MovieImage")]
pub struct ImageInfo {
    /// The cell or texture and its file, for the user.
    pub source: String,
    pub width: i32,
    pub height: i32,
    /// It is shown in place of the one that was asked for.
    pub substitute: bool,
}

struct Found {
    tpf: Arc<Tpf>,
    /// The texture.
    index: usize,
    rect: CellRect,
    source: String,
    is_substitute: bool,
}

impl MovieImages {
    /// Reads everything again when it is needed next.
    pub fn forget(&mut self) {
        *self = Self { reloads: self.reloads + 1, ..Self::default() };
    }

    /// Another one means that images can be others.
    pub fn version(project: &Project) -> Result<String> {
        let reloads = project.parts.get::<Self>()?.reloads;
        let layouts = project.parts.get::<LayoutBank>().map_or(0, LayoutBank::version);
        let textures = project.parts.get::<TextureBank>()?.version();
        let config = project.parts.get::<MovieConfiguration>()?.version();
        Ok(format!("{reloads}.{layouts}.{textures}.{config}"))
    }

    fn cells(&self, project: &Project) -> Result<Arc<Cells>> {
        // The editor can be loaded without them, when they can't be read
        let Ok(bank) = project.parts.get::<LayoutBank>() else { return Ok(Arc::default()) };
        let mut known = self.cells.lock();
        if let Some((version, cells)) = &*known {
            if *version == bank.version() {
                return Ok(cells.clone());
            }
        }
        let mut cells = Cells::new();
        // A low sheet only has those that no other one has
        for is_low in [false, true] {
            for container in bank.containers().iter().filter(|container| container.is_low() == is_low) {
                let Some(tpf) = tpf_of(project, container)? else { continue };
                for layout in &container.layouts {
                    for (sheet, cell) in layout.atlases().flat_map(|atlas| {
                        let sheet = sheet_of(atlas);
                        cells_of(atlas).map(move |cell| (sheet.clone(), cell))
                    }) {
                        let name = cell.get("name").unwrap_or_default();
                        cells.entry(stem(&name)).or_insert_with(|| CellOf {
                            tpf: tpf.path.clone(),
                            sheet,
                            rect: rect_of(cell),
                            name,
                            layout: layout.file_name().to_owned(),
                        });
                    }
                }
            }
        }
        let cells = Arc::new(cells);
        *known = Some((bank.version(), cells.clone()));
        Ok(cells)
    }
}

/// The TPFs whose textures are images by their own names: those of the menu's folder, its high one and those of the languages. Not
/// those of items and maps.
fn candidates(project: &Project) -> Result<Vec<FileEntry>> {
    let is_one = |entry: &&FileEntry| {
        let folder = entry.path.parent();
        let folder = folder.key();
        let is_low = folder.ends_with("/low") || entry.name.to_lowercase().ends_with("_l");
        &*entry.extension == "tpf"
            && folder.starts_with("/menu")
            && folder.matches('/').count() <= 3
            && !["/knowledge", "/mapimage", "/low", "/tex", "/icon"].iter().any(|other| folder.contains(other))
            && !is_low
    };
    let order = |entry: &FileEntry| match entry.path.parent().key() {
        "/menu" => 0,
        folder if folder.ends_with("/hi") => 1,
        folder if folder.contains("engus") => 2,
        _ => 3,
    };
    let locator = &project.parts.get::<ProjectModel>()?.locator;
    let mut found: Vec<_> = locator.list(FileKind::Textures).iter().filter(is_one).cloned().collect();
    found.sort_by(|a, b| order(a).cmp(&order(b)).then_with(|| a.path.key().cmp(b.path.key())));
    Ok(found)
}

/// Finds images, with everything read from the editor up front.
pub struct Finder {
    reader: Reader,
    config: MovieConfiguration,
    cells: Arc<Cells>,
    candidates: Vec<FileEntry>,
    /// Of the containers that are open.
    open: HashMap<VfsPath, Arc<Tpf>>,
    files: Arc<Mutex<Files>>,
    /// The textures of the candidates by name, once they are needed.
    direct: Option<HashMap<String, (VfsPath, String)>>,
}

impl Finder {
    pub fn new(cx: &TaskContext) -> Result<Self> {
        cx.read(|project| {
            let images = project.parts.get::<MovieImages>()?;
            let open = project.parts.get::<TextureBank>()?.containers().iter();
            let open = open.filter(|container| container.entry.path.key().starts_with("/menu"));
            let first = |container: &crate::bank::Container| {
                Some((container.entry.path.clone(), container.tpfs().next()?.1.tpf.clone()))
            };
            Ok(Self {
                reader: Reader::new(project)?,
                config: project.parts.get::<MovieConfiguration>()?.clone(),
                cells: images.cells(project)?,
                candidates: candidates(project)?,
                open: open.filter_map(first).collect(),
                files: images.files.clone(),
                direct: None,
            })
        })
    }

    /// The image to show for a name: the user's substitute if there is one that can be found, or else the one with that name.
    fn find(&mut self, cx: &TaskContext, name: &str) -> Result<Option<Found>> {
        let substitute = self.config.substitute(name).filter(|name| !name.trim().is_empty()).map(str::to_owned);
        if let Some(substitute) = substitute {
            if let Some(mut found) = self.find_exact(cx, &substitute)? {
                let arguments: [&dyn sb_settings::localization::Argument; 2] = [&substitute, &found.source];
                found.source = self.reader.words.format("TEXVIEW_ScaleformConfig_Substitute_Source", &arguments);
                found.is_substitute = true;
                return Ok(Some(found));
            }
        }
        self.find_exact(cx, name)
    }

    /// The image with just this name.
    fn find_exact(&mut self, cx: &TaskContext, name: &str) -> Result<Option<Found>> {
        if name.is_empty() {
            return Ok(None);
        }
        let stem = stem(name);
        if let Some(cell) = self.cells.get(&stem).cloned() {
            if let Some(tpf) = self.tpf(&cell.tpf) {
                let CellOf { sheet, rect, name, layout, .. } = &cell;
                let source = format!("{name} in {sheet} ({layout}, {})", cell.tpf.as_str());
                if let Some(found) = in_sheet(tpf, sheet, Some(*rect), source) {
                    return Ok(Some(found));
                }
            }
        }
        let Some((path, texture)) = self.direct(cx)?.get(&stem).cloned() else { return Ok(None) };
        let source = format!("{texture} ({})", path.as_str());
        Ok(self.tpf(&path).and_then(|tpf| in_sheet(tpf, &texture, None, source)))
    }

    fn direct(&mut self, cx: &TaskContext) -> Result<&HashMap<String, (VfsPath, String)>> {
        if self.direct.is_none() {
            let textures = self.candidates.par_iter().map(|entry| {
                cx.check()?;
                Ok((&entry.path, self.textures(&entry.path)))
            });
            let mut direct = HashMap::new();
            for (path, textures) in textures.collect::<Result<Vec<_>>>()? {
                for texture in textures.iter() {
                    direct.entry(texture.to_lowercase()).or_insert_with(|| (path.clone(), texture.clone()));
                }
            }
            self.direct = Some(direct);
        }
        Ok(self.direct.get_or_insert_default())
    }

    /// The textures of a TPF.
    fn textures(&self, path: &VfsPath) -> Arc<Vec<String>> {
        if let Some(tpf) = self.open.get(path) {
            return Arc::new(names(tpf));
        }
        if let Some(textures) = self.files.lock().textures.get(path) {
            return textures.clone();
        }
        self.tpf(path);
        self.files.lock().textures.get(path).cloned().unwrap_or_default()
    }

    /// A TPF as the editor has it, or else as the file is. `None` for one that can't be read, which is in the log.
    fn tpf(&self, path: &VfsPath) -> Option<Arc<Tpf>> {
        if let Some(tpf) = self.open.get(path) {
            return Some(tpf.clone());
        }
        let find = |files: &mut Files| {
            let found = files.tpfs.remove(files.tpfs.iter().position(|(other, _)| other == path)?);
            files.tpfs.push(found.clone());
            Some(found.1)
        };
        {
            let mut files = self.files.lock();
            if let Some(tpf) = find(&mut files) {
                return Some(tpf);
            }
            if files.textures.get(path).is_some_and(|textures| textures.is_empty()) {
                return None;
            }
        }
        let read = || self.reader.tpf(path.file_name(), &self.reader.data(self.reader.files.fs(), path)?);
        let tpf = read().map(Arc::new);
        let mut files = self.files.lock();
        if let Some(tpf) = find(&mut files) {
            return Some(tpf);
        }
        let tpf = match tpf {
            Ok(tpf) => tpf,
            Err(error) => {
                let message = self.reader.words.format("TEXVIEW_Movie_Log_Tpf_Failed", &[&path.as_str()]);
                tracing::error!("{message} {error}");
                files.textures.insert(path.clone(), Arc::default());
                return None;
            }
        };
        files.textures.insert(path.clone(), Arc::new(names(&tpf)));
        files.tpfs.push((path.clone(), tpf.clone()));
        let size = |tpf: &Tpf| tpf.textures.iter().map(|texture| texture.bytes.len()).sum::<usize>();
        let mut kept: usize = files.tpfs.iter().map(|(_, tpf)| size(tpf)).sum();
        while kept > KEPT && files.tpfs.len() > 1 {
            kept -= size(&files.tpfs.remove(0).1);
        }
        Some(tpf)
    }

    /// For each name what is shown for it, or `None` for one that isn't found.
    pub fn infos(&mut self, cx: &TaskContext, names: &[String], exact: bool) -> Result<Vec<Option<ImageInfo>>> {
        let info = |name: &String| {
            cx.check()?;
            let info = |found: Found| ImageInfo {
                source: found.source,
                width: found.rect.width,
                height: found.rect.height,
                substitute: found.is_substitute,
            };
            let found = if exact { self.find_exact(cx, name)? } else { self.find(cx, name)? };
            Ok(found.map(info))
        };
        names.iter().map(info).collect()
    }

    /// The names that can be shown, without their extensions, for choosing one.
    pub fn names(&mut self, cx: &TaskContext) -> Result<Vec<String>> {
        let cells: Vec<_> = self.cells.values().map(|cell| without_extensions(&cell.name).to_owned()).collect();
        let direct = self.direct(cx)?.keys().cloned();
        // The names of cells first, which are in their own case
        let mut names: Vec<_> = cells.into_iter().chain(direct).map(|name| (name.to_lowercase(), name)).collect();
        names.sort_by(|a, b| a.0.cmp(&b.0));
        names.dedup_by(|a, b| a.0 == b.0);
        Ok(names.into_iter().map(|(_, name)| name).collect())
    }

    /// The image for a name: its width and height as little-endian numbers of 32 bits, and then its pixels, four bytes each. One
    /// with more than 4096 pixels on a side is smaller.
    pub fn pixels(&mut self, cx: &TaskContext, name: &str) -> Result<Bytes> {
        let missing = || AppError::not_found(self.reader.words.get("TEXVIEW_Movie_Image_Missing_TT").to_string());
        let missing = missing();
        let Some(found) = self.find(cx, name)? else { return Err(missing) };
        let pictures = cx.read(|project| Ok(project.parts.get::<Pictures>()?.share()))?;
        let texture = pictures.decoded(cx, &found.tpf, &found.tpf.textures[found.index])?;
        let CellRect { x, y, width, height } = found.rect;
        let largest = width.max(height).max(0) as usize;
        // The mip levels of the first image come first
        let fits = |level: &usize| largest >> level <= LARGEST_PART;
        let level = (0..texture.metadata.mip_levels).find(fits).unwrap_or(texture.metadata.mip_levels.max(1) - 1);
        let image = texture.images.get(level).ok_or_else(|| missing.clone())?;
        let range = |start: i32, length: i32, end: usize| {
            let at = |place: i64| (place.max(0) as usize >> level).min(end);
            let first = at(start.into());
            let last = at(i64::from(start) + i64::from(length)).max(first);
            first..last.min(first + LARGEST_PART)
        };
        let columns = range(x, width, image.width());
        let rows = range(y, height, image.height());
        if columns.is_empty() || rows.is_empty() {
            return Err(missing);
        }
        cx.check()?;
        let part = part_to_rgba8(image, columns, rows).map_err(failed)?;
        Ok(with_head(&[part.width(), part.height()], part.pixels()))
    }
}

fn names(tpf: &Tpf) -> Vec<String> {
    tpf.textures.iter().map(|texture| texture.name.clone()).collect()
}

/// A part of a texture, or all of it. `None` when there is no such texture.
fn in_sheet(tpf: Arc<Tpf>, sheet: &str, rect: Option<CellRect>, source: String) -> Option<Found> {
    let sheet = sheet.to_lowercase();
    let index = tpf.textures.iter().position(|texture| texture.name.to_lowercase() == sheet)?;
    let info = get_info(&tpf, &tpf.textures[index]);
    if info.width <= 0 || info.height <= 0 {
        return None;
    }
    let rect = rect.unwrap_or(CellRect { x: 0, y: 0, width: info.width, height: info.height });
    Some(Found { tpf, index, rect, source, is_substitute: false })
}

#[cfg(test)]
mod tests {
    use super::{stem, without_extensions};

    #[test]
    fn all_extensions_of_images_go() {
        assert_eq!(stem("MENU_Clock.tif.TGA"), "menu_clock");
        assert_eq!(stem("W:\\menu/a.b\\Icon.b.png"), "icon.b");
        assert_eq!(without_extensions(".tga"), ".tga");
        assert_eq!(without_extensions("Ä.png"), "Ä");
        assert_eq!(without_extensions("a.tgaÄ"), "a.tgaÄ");
    }
}
