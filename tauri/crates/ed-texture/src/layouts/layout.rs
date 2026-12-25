//! A layout and its cells (`ShoeboxLayout.cs`, `TextureAtlas.cs`, `SubTexture.cs`).

use std::path::PathBuf;
use std::sync::Arc;

use sb_contract::Result;

use super::document::{Document, Element};
use super::geometry::CellPlace;
use super::{ATLAS, CELL};
use crate::transfer::CellRect;

/// One `.layout` file.
#[derive(Debug, Clone)]
pub struct Layout {
    /// Unlike those of the others in the container: the name in the binder, or that of the file, after `project:` for one of the
    /// project.
    pub key: String,
    pub source: LayoutSource,
    /// The file it was read from. An unedited layout is written as it was.
    pub original: Arc<[u8]>,
    pub document: Document,
    /// Why the file can't be kept as it is, and so can't be edited.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutSource {
    /// A file of a binder of the game.
    Binder,
    /// One of the layouts that come with Smithbox, or one of the project over them.
    File(PathBuf),
    Project,
}

impl Layout {
    /// `ids` are taken when it goes into a project, with [`Document::number`].
    pub fn read(key: String, source: LayoutSource, bytes: Vec<u8>) -> Result<Self> {
        let (document, problem) = match Document::parse(&bytes) {
            Ok(document) => (document, None),
            Err(error) => (Document::simplify(&bytes)?, Some(error.message)),
        };
        Ok(Self { key, source, original: bytes.into(), document, problem })
    }

    pub fn is_editable(&self) -> bool {
        self.problem.is_none()
    }

    /// What a save writes.
    pub fn bytes(&self) -> Arc<[u8]> {
        match self.is_editable() {
            true => self.document.to_bytes().into(),
            false => self.original.clone(),
        }
    }

    /// The name of its file, without folders.
    pub fn file_name(&self) -> &str {
        let name = self.key.strip_prefix(super::PROJECT_KEY).unwrap_or(&self.key);
        name.rsplit(['\\', '/']).next().unwrap_or(name)
    }

    pub fn atlases(&self) -> impl Iterator<Item = &Element> + Clone {
        self.document.elements().filter(|element| element.name == ATLAS)
    }
}

/// The name of the texture that an atlas describes.
pub fn sheet_of(atlas: &Element) -> String {
    let path = atlas.get("imagePath").unwrap_or_default();
    let name = path.rsplit(['\\', '/']).next().unwrap_or_default();
    name.rfind('.').map_or(name, |dot| &name[..dot]).to_owned()
}

pub fn cells_of(atlas: &Element) -> impl Iterator<Item = &Element> + Clone {
    atlas.elements().filter(|element| element.name == CELL)
}

/// A number of a cell or atlas, 0 without one.
pub fn number(element: &Element, name: &str) -> i32 {
    element.get(name).and_then(|value| value.trim().parse().ok()).unwrap_or(0)
}

pub fn rect_of(cell: &Element) -> CellRect {
    let [x, y, width, height] = ["x", "y", "width", "height"].map(|name| number(cell, name));
    CellRect { x, y, width, height }
}

pub fn place_of(cell: &Element) -> CellPlace {
    CellPlace { name: cell.get("name").unwrap_or_default(), rect: rect_of(cell) }
}

pub fn places_of(atlas: &Element) -> Vec<CellPlace> {
    cells_of(atlas).map(place_of).collect()
}

/// Half the size it is shown in, as some of Nightreign and of the low sheets.
pub fn is_half(cell: &Element) -> bool {
    cell.get("half").as_deref() == Some("1")
}

/// The size it is shown in follows the size on the sheet, unless it is a half one.
pub fn sync_original(cell: &mut Element) {
    if cell.has("originalWidth") && !is_half(cell) {
        for (original, size) in [("originalWidth", "width"), ("originalHeight", "height")] {
            let size = cell.get(size).unwrap_or_default();
            cell.set(original, size);
        }
    }
}

/// A new cell that looks like another one in the file, and has its other attributes.
pub fn cell_like(template: Option<&Element>, name: &str, rect: CellRect) -> Element {
    let mut cell = template.cloned().unwrap_or_else(|| Element::new(CELL, &[]));
    cell.set("name", name);
    for (attribute, value) in [("x", rect.x), ("y", rect.y), ("width", rect.width), ("height", rect.height)] {
        cell.set(attribute, value.to_string());
    }
    if template.is_none() {
        cell.set("half", "0");
    }
    sync_original(&mut cell);
    cell
}

/// A layout without cells for a sheet that has none, which looks like another one (`PrepareNewLayout`).
pub fn new_layout(like: &Layout, sheet: &str, width: i32, height: i32) -> Option<Document> {
    let mut document = like.document.clone();
    let atlas = document.elements_mut().find(|element| element.name == ATLAS)?;
    let last = atlas.children.pop().filter(|node| node.spaces().is_some());
    atlas.children = last.into_iter().collect();
    let path = atlas.get("imagePath").unwrap_or_default();
    let (folder, file) = path.split_at(path.rfind(['\\', '/']).map_or(0, |slash| slash + 1));
    let extension = file.find('.').map_or(".png", |dot| &file[dot..]);
    atlas.set("imagePath", format!("{folder}{sheet}{extension}"));
    for (name, size) in [("width", width), ("height", height)] {
        if atlas.has(name) {
            atlas.set(name, size.to_string());
        }
    }
    Some(document)
}
