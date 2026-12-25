//! Images into cells of a layout, and new cells for images (the cell part of `TextureImport.cs`). Only the blocks of the sheet
//! under those cells are encoded again.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sb_contract::{Action, AppError, Description, Project, Result, TaskContext};
use sb_settings::{Localization, Settings};
use sb_texture::image_file_size;

use super::bank::LayoutBank;
use super::document::Element;
use super::edit::{check_editable, insert, EditLayout, Edited, LayoutChange};
use super::geometry::{free_spot, CellPlace};
use super::layout::{cells_of, places_of, rect_of};
use crate::transfer::{file_name, images_in, import_cells, CellRect, CellSource, ImportReport, SheetCells, SheetImage};

/// Sheets don't grow beyond this.
const LARGEST: i32 = 8192;

fn step(words: &Localization, key: &str, names: &str) -> Description {
    Description::new(format!("{}: {names}", words.get(key)))
}

/// A report of nothing.
fn nothing(message: String, failed: Vec<String>) -> ImportReport {
    let message = [message].into_iter().chain(failed.iter().cloned()).collect::<Vec<_>>().join("\n");
    ImportReport { message, failed, ..ImportReport::default() }
}

/// The cells by their places, each place once, in the order of the layout.
fn by_place<'a>(cells: impl Iterator<Item = &'a Element>) -> Vec<(CellRect, Vec<String>)> {
    let mut places: Vec<(CellRect, Vec<String>)> = Vec::new();
    let mut known = HashMap::new();
    for cell in cells {
        let rect = rect_of(cell);
        let index = *known.entry(rect).or_insert_with(|| {
            places.push((rect, Vec::new()));
            places.len() - 1
        });
        places[index].1.push(cell.get("name").unwrap_or_default());
    }
    places
}

/// Puts one image into each selected cell.
pub fn replace_selected(cx: &TaskContext, view: u32, file: &Path) -> Result<ImportReport> {
    let words = cx.shared().get::<Localization>();
    let (texture, cells) = cx.read(|project| {
        let edited = Edited::shown(project, view)?;
        let source = |(cell, names): (CellRect, Vec<String>)| CellSource {
            name: names.into_iter().next().unwrap_or_default(),
            cell,
            image: SheetImage::File(file.to_owned()),
        };
        let cells: Vec<_> = by_place(edited.selected.iter().copied()).into_iter().map(source).collect();
        Ok((edited.sheet.texture, cells))
    })?;
    if cells.is_empty() {
        return Err(AppError::refused(words.get("TEXVIEW_TexImport_Cells_None")));
    }
    let step = step(&words, "TEXVIEW_TexImport_Replace_Cell", &file_name(file));
    import_cells(cx, view, step, vec![SheetCells { texture, cells, grow: None }], true, |_, _| Ok(Vec::new()))
}

/// Puts each image of a folder into the cell with its name. Of cells at the same place the first one with an image counts.
pub fn replace_from_folder(cx: &TaskContext, view: u32, folder: &Path) -> Result<ImportReport> {
    let words = cx.shared().get::<Localization>();
    let images = images_in(folder)?;
    let images: HashMap<_, _> = images.into_iter().map(|(name, file)| (name.to_lowercase(), file)).collect();
    let (texture, count, cells) = cx.read(|project| {
        let edited = Edited::shown(project, view)?;
        let source = |(cell, names): (CellRect, Vec<String>)| {
            let image = |name: &String| images.get(&stem(name).to_lowercase());
            let (name, file) = names.iter().find_map(|name| Some((name, image(name)?)))?;
            Some(CellSource { name: name.clone(), cell, image: SheetImage::File(file.clone()) })
        };
        let cells: Vec<_> = by_place(cells_of(edited.atlas)).into_iter().filter_map(source).collect();
        Ok((edited.sheet.texture, cells_of(edited.atlas).count(), cells))
    })?;
    if cells.is_empty() {
        let folder = folder.to_string_lossy();
        let message = words.format("TEXVIEW_TexImport_Status_No_Cell_Matches", &[&count, &folder.as_ref()]);
        return Ok(nothing(message, Vec::new()));
    }
    let step = step(&words, "TEXVIEW_TexImport_Replace_Cells_Folder", &file_name(folder));
    import_cells(cx, view, step, vec![SheetCells { texture, cells, grow: None }], true, |_, _| Ok(Vec::new()))
}

/// Without the last extension.
pub(super) fn stem(name: &str) -> &str {
    name.rfind('.').map_or(name, |dot| &name[..dot])
}

/// A cell that a sheet shall get.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub name: String,
    pub width: i32,
    pub height: i32,
}

/// Where new cells come.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// The index of each wanted cell that has a place, with that place.
    pub places: Vec<(usize, CellRect)>,
    /// The size the sheet needs, when it has to grow.
    pub grow: Option<(i32, i32)>,
    /// One line for each cell that got none.
    pub failed: Vec<String>,
}

/// Finds places for new cells on a sheet: down, then across, on whole blocks. With `may_grow` the sheet is doubled when it is
/// full, the height first.
pub fn plan(words: &Localization, cells: &[CellPlace], wanted: &[Wanted], size: (i32, i32), may_grow: bool) -> Plan {
    let mut taken: Vec<_> = cells.iter().map(|cell| cell.rect).collect();
    let mut names: HashSet<_> = cells.iter().map(|cell| cell.name.to_lowercase()).collect();
    let (mut now, mut plan) = (size, Plan::default());
    for (index, Wanted { name, width, height }) in wanted.iter().enumerate() {
        if *width <= 0 || *height <= 0 {
            plan.failed.push(words.format("TEXVIEW_TexImport_Cell_No_Size", &[name]));
            continue;
        }
        if names.contains(&name.to_lowercase()) {
            plan.failed.push(words.format("TEXVIEW_TexImport_Cell_Exists", &[name]));
            continue;
        }
        let mut grown = now;
        let place = loop {
            let place = free_spot(&taken, *width, *height, grown.0, grown.1);
            if place.is_some() || !may_grow || grown.0 >= LARGEST && grown.1 >= LARGEST || grown.0 <= 0 || grown.1 <= 0
            {
                break place;
            }
            match grown.1 <= grown.0 && grown.1 < LARGEST {
                true => grown.1 *= 2,
                false => grown.0 *= 2,
            }
        };
        // C# leaves the sheet at its largest after an image that is too large for it
        let Some(place) = place else {
            plan.failed.push(words.format("TEXVIEW_TexImport_Cell_No_Space", &[name, width, height]));
            continue;
        };
        now = grown;
        taken.push(place);
        names.insert(name.to_lowercase());
        plan.places.push((index, place));
    }
    plan.grow = (now != size).then_some(now);
    plan
}

/// New cells of a layout, to be added with the images that come into them.
#[derive(Debug, Clone)]
pub struct NewCells {
    pub atlas: u32,
    /// What they look like.
    pub template: Option<u32>,
    pub cells: Vec<NewCell>,
    /// The sheet grows to this size.
    pub grow: Option<(i32, i32)>,
    /// Of the layouts when the places were found.
    pub version: u32,
}

#[derive(Debug, Clone)]
pub struct NewCell {
    pub place: CellPlace,
    /// Other attributes than those of the template.
    pub attributes: Vec<(&'static str, String)>,
}

impl NewCells {
    /// For the `more` of [`import_cells`]. An error when a layout was changed since, because the places can be taken.
    pub fn action(self, project: &Project, view: u32, step: &str) -> Result<Vec<Box<dyn Action>>> {
        let bank = project.parts.get::<LayoutBank>()?;
        let found = bank.atlas(self.atlas)?;
        check_editable(project, found.layout)?;
        if bank.version() != self.version {
            let words = project.shared.get::<Localization>();
            let sheet = super::layout::sheet_of(found.atlas);
            return Err(AppError::conflict(words.format("TEXVIEW_TexImport_Cells_Changed", &[&sheet])));
        }
        let mut changes = Vec::new();
        if let Some((width, height)) = self.grow {
            let mut atlas = found.atlas.clone();
            for (name, size) in [("width", width), ("height", height)] {
                if atlas.has(name) {
                    atlas.set(name, size.to_string());
                }
            }
            if atlas.attributes != found.atlas.attributes {
                changes.push(LayoutChange::Attributes(self.atlas, atlas.attributes));
            }
        }
        let template = cells_of(found.atlas).find(|cell| Some(cell.id) == self.template);
        for (index, new) in (cells_of(found.atlas).count()..).zip(&self.cells) {
            let mut change = insert(project, found.atlas, index, template, &new.place);
            if let LayoutChange::Insert { cell, .. } = &mut change {
                new.attributes.iter().for_each(|(name, value)| cell.set(name, value));
            }
            changes.push(change);
        }
        Ok(vec![Box::new(EditLayout::new(view, step, changes))])
    }
}

/// Adds the report of what had no place to that of the import.
pub(super) fn with_failed(mut report: ImportReport, failed: Vec<String>) -> ImportReport {
    let lines = [report.message].into_iter().chain(failed.iter().cloned()).collect::<Vec<_>>();
    report.message = lines.join("\n");
    report.failed.extend(failed);
    report
}

pub(crate) fn whole(size: (i32, i32)) -> (usize, usize) {
    (size.0.max(0) as usize, size.1.max(0) as usize)
}

/// Adds each image as a cell with the name of its file, in free places of the sheet. The settings
/// `TextureViewerImport_CellSizeMode` and `TextureViewerImport_GrowSheet` say how large, and whether the sheet can grow.
pub fn insert_images(cx: &TaskContext, view: u32, files: &[PathBuf]) -> Result<ImportReport> {
    let words = cx.shared().get::<Localization>();
    let settings: Arc<Settings> = cx.shared().get();
    let settings = &settings.texture_viewer;
    let (sheet, atlas, cells, template, version) = cx.read(|project| {
        let edited = Edited::of(project, view)?;
        let version = project.parts.get::<LayoutBank>()?.version();
        let template = edited.template().map(|cell| (cell.id, super::layout::place_of(cell)));
        Ok((edited.sheet.clone(), edited.atlas.id, places_of(edited.atlas), template, version))
    })?;
    let like = template.as_ref().map(|(_, place)| place);
    let extension = like.map_or(".png", |like| &like.name[stem(&like.name).len()..]);
    let size = like.filter(|like| settings.TextureViewerImport_CellSizeMode == 1 && like.rect.width > 0);

    let mut wanted = Vec::new();
    for (index, file) in files.iter().enumerate() {
        cx.progress(index, files.len())?;
        let (width, height) = match size {
            Some(like) => (like.rect.width, like.rect.height),
            None => size_of(file).unwrap_or_default(),
        };
        let name = file.file_stem().unwrap_or_default().to_string_lossy();
        wanted.push(Wanted { name: format!("{name}{extension}"), width, height });
    }
    let may_grow = settings.TextureViewerImport_GrowSheet;
    let plan = plan(&words, &cells, &wanted, (sheet.width, sheet.height), may_grow);
    if plan.places.is_empty() {
        return Ok(nothing(words.get("TEXVIEW_TexImport_Status_Nothing_Inserted").to_string(), plan.failed));
    }

    let new = |(index, rect): &(usize, CellRect)| NewCell {
        place: CellPlace { name: wanted[*index].name.clone(), rect: *rect },
        attributes: Vec::new(),
    };
    let source = |(index, rect): &(usize, CellRect)| CellSource {
        name: wanted[*index].name.clone(),
        cell: *rect,
        image: SheetImage::File(files[*index].clone()),
    };
    let sheets = vec![SheetCells {
        texture: sheet.texture,
        cells: plan.places.iter().map(source).collect(),
        grow: plan.grow.map(whole),
    }];
    let cells = plan.places.iter().map(new).collect();
    let new = NewCells { atlas, template: template.map(|(id, _)| id), cells, grow: plan.grow, version };
    let names: Vec<_> = sheets[0].cells.iter().map(|cell| cell.name.as_str()).collect();
    let step = step(&words, "TEXVIEW_TexImport_Insert_Cells", &names.join(", "));
    let name = step.name.clone();
    let report = import_cells(cx, view, step, sheets, true, move |project, _| new.action(project, view, &name))?;
    Ok(with_failed(report, plan.failed))
}

fn size_of(file: &Path) -> Option<(i32, i32)> {
    let extension = file.extension().and_then(OsStr::to_str).map_or(String::new(), |extension| format!(".{extension}"));
    let (width, height) = image_file_size(&std::fs::read(file).ok()?, &extension).ok()?;
    Some((i32::try_from(width).ok()?, i32::try_from(height).ok()?))
}
