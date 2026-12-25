//! The low sheet of a high one: the small copy that the games have in `/menu/low`, or in a file with `_l` in Nightreign. It is
//! packed on its own, with some of its cells at half the size (`LayoutEditor.FindLowTwin`, `TextureImport.SyncCellsToLowTwin`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_contract::{AppError, Description, DocId, Project, Result, TaskContext};
use sb_project::project_model::FileEntry;
use sb_project::vfs::VfsPath;
use sb_settings::{Localization, Settings};
use sb_texture::is_editable;
use serde::Serialize;
use ts_rs::TS;

use super::bank::{sheet, tpf_of, LayoutBank, Sheet};
use super::cells::{plan, whole, with_failed, NewCell, NewCells, Wanted};
use super::edit::Edited;
use super::geometry::{twin_scale, twin_scale_for, CellPlace};
use super::layout::{cells_of, place_of, places_of};
use crate::bank::{open, TextureBank};
use crate::transfer::{import_cells, CellRect, CellSource, ImportReport, SheetCells, SheetImage};

/// The low sheet of the one a view shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
pub struct LowSheet {
    /// Why cells can't be copied to it. Then nothing else is known.
    pub problem: Option<String>,
    /// The binder with its layout.
    pub path: String,
    pub width: i32,
    pub height: i32,
    pub cells: usize,
    /// Most of its cells are half as large.
    pub half: bool,
    /// The cells of the high sheet that it doesn't have.
    pub missing: Vec<u32>,
    /// All of this can be different when one of these is.
    pub docs: Vec<DocId>,
}

/// The path of the low binder. `None` for one that isn't a high one.
fn low_path(entry: &FileEntry) -> Option<VfsPath> {
    let path = entry.path.as_str();
    let lower = path.to_ascii_lowercase();
    let low = if lower.contains("/hi/") {
        let mut low = String::new();
        let mut rest = 0;
        for (at, found) in lower.match_indices("/hi/") {
            // Two that share a slash
            if at < rest {
                continue;
            }
            low += &path[rest..at];
            low += "/low/";
            rest = at + found.len();
        }
        low + &path[rest..]
    } else if entry.name.to_ascii_lowercase().ends_with("_h") {
        path.replace(&format!("{}.", entry.name), &format!("{}_l.", &entry.name[..entry.name.len() - 2]))
    } else {
        return None;
    };
    VfsPath::new(&low).ok()
}

/// What is known of a low sheet before its TPF is open.
struct Found {
    doc: DocId,
    path: VfsPath,
    atlas: u32,
    tpf: FileEntry,
}

/// A low sheet that can be edited.
pub(crate) struct Low {
    path: VfsPath,
    pub atlas: u32,
    pub sheet: Sheet,
    docs: Vec<DocId>,
}

/// `None` when the sheet of the view isn't a high one, and otherwise the low one, or why there is none.
fn find(cx: &TaskContext, view: u32) -> Result<Option<std::result::Result<Low, String>>> {
    let (atlas, name) = cx.read(|project| {
        let edited = Edited::shown(project, view)?;
        Ok((edited.atlas.id, edited.sheet.name))
    })?;
    find_for(cx, atlas, name)
}

/// The same for the atlas of a sheet.
pub(crate) fn find_for(cx: &TaskContext, atlas: u32, name: String) -> Result<Option<std::result::Result<Low, String>>> {
    let words = cx.shared().get::<Localization>();
    let found = cx.read(|project| {
        let entry = &project.parts.get::<LayoutBank>()?.atlas(atlas)?.container.entry;
        let Some(path) = entry.as_ref().and_then(low_path) else { return Ok(None) };
        find_layout(project, &words, path, &name).map(|found| Some((found, name.clone())))
    })?;
    let (found, name) = match found {
        None => return Ok(None),
        Some((Err(problem), _)) => return Ok(Some(Err(problem))),
        Some((Ok(found), name)) => (found, name),
    };

    let missing = || words.format("TEXVIEW_Layout_Twin_No_Texture", &[&name, &found.tpf.path.as_str()]);
    let tpf = match open(cx, &found.tpf.path) {
        Ok(doc) => doc,
        Err(error) if error.code == sb_contract::ErrorCode::Cancelled => return Err(error),
        Err(error) => return Ok(Some(Err(format!("{}\n{}", missing(), error.message)))),
    };
    cx.read(|project| {
        let container = project.parts.get::<TextureBank>()?.container(tpf)?;
        let content = container.tpfs().next().map(|(_, content)| content).filter(|tpf| is_editable(Some(&tpf.tpf)));
        let texture =
            content.and_then(|tpf| tpf.textures().find(|(_, texture)| super::bank::same(&texture.name, &name)));
        let Some((texture, _)) = texture else { return Ok(Some(Err(missing()))) };
        let layout = project.parts.get::<LayoutBank>()?.atlas(found.atlas)?.layout;
        if !layout.is_editable() {
            return Ok(Some(Err(words.get("TEXVIEW_Layout_Twin_Read_Only").to_string())));
        }
        let (sheet, docs) = (sheet(project, texture)?, vec![found.doc, tpf]);
        Ok(Some(Ok(Low { path: found.path.clone(), atlas: found.atlas, sheet, docs })))
    })
}

/// The error is for the user.
fn find_layout(
    project: &Project,
    words: &Localization,
    path: VfsPath,
    sheet: &str,
) -> Result<std::result::Result<Found, String>> {
    let shown = path.as_str();
    let bank = project.parts.get::<LayoutBank>()?;
    let is_it = |entry: &FileEntry| entry.path == path;
    let container = bank.containers().iter().find(|container| container.entry.as_ref().is_some_and(is_it));
    let Some(container) = container else {
        return Ok(Err(words.format("TEXVIEW_Layout_Twin_No_Binder", &[&shown])));
    };
    let Some(found) = container.atlas(sheet) else {
        return Ok(Err(words.format("TEXVIEW_Layout_Twin_No_Atlas", &[&sheet, &shown])));
    };
    let Some(tpf) = tpf_of(project, container)? else {
        return Ok(Err(words.format("TEXVIEW_Layout_Twin_No_TPF", &[&shown])));
    };
    Ok(Ok(Found { doc: container.doc, path: path.clone(), atlas: found.atlas.id, tpf }))
}

/// The low sheet of the one a view shows. `None` when that isn't a high one. Opens the TPF of the low one.
pub fn low_sheet(cx: &TaskContext, view: u32) -> Result<Option<LowSheet>> {
    let low = match find(cx, view)? {
        None => return Ok(None),
        Some(Err(problem)) => return Ok(Some(LowSheet { problem: Some(problem), ..LowSheet::default() })),
        Some(Ok(low)) => low,
    };
    cx.read(|project| {
        let edited = Edited::shown(project, view)?;
        let atlas = project.parts.get::<LayoutBank>()?.atlas(low.atlas)?.atlas;
        let cells = places_of(atlas);
        let names: HashSet<_> = cells.iter().map(|cell| cell.name.to_lowercase()).collect();
        let is_missing = |place: CellPlace| !names.contains(&place.name.to_lowercase());
        let missing = cells_of(edited.atlas).filter(|cell| is_missing(place_of(cell))).map(|cell| cell.id);
        Ok(Some(LowSheet {
            problem: None,
            path: low.path.as_str().to_owned(),
            width: low.sheet.width,
            height: low.sheet.height,
            cells: cells.len(),
            half: twin_scale(&places_of(edited.atlas), &cells) != 1.0,
            missing: missing.collect(),
            docs: low.docs,
        }))
    })
}

/// Copies cells of the sheet of a view to its low one, in one step. Those that it has by name get the new pixels in their size.
/// The others are added in free places, in the size that the setting `TextureViewerTwin_ScaleMode` says.
pub fn copy_to_low(cx: &TaskContext, view: u32, cells: &[u32]) -> Result<ImportReport> {
    let words = cx.shared().get::<Localization>();
    let settings: Arc<Settings> = cx.shared().get();
    let settings = &settings.texture_viewer;
    let low = match find(cx, view)? {
        Some(Ok(low)) => low,
        Some(Err(problem)) => return Err(AppError::refused(problem)),
        None => return Err(AppError::refused(words.get("TEXVIEW_Layout_Twin_Not_High"))),
    };
    let (texture, high, wanted, there, template, version) = cx.read(|project| {
        let edited = Edited::shown(project, view)?;
        let bank = project.parts.get::<LayoutBank>()?;
        let atlas = bank.atlas(low.atlas)?.atlas;
        let wanted: HashSet<_> = cells.iter().copied().collect();
        let wanted = cells_of(edited.atlas).filter(|cell| wanted.contains(&cell.id)).map(place_of).collect::<Vec<_>>();
        let template = cells_of(atlas).last().map(|cell| cell.id);
        Ok((edited.sheet.texture, places_of(edited.atlas), wanted, places_of(atlas), template, bank.version()))
    })?;

    let mut by_name = HashMap::new();
    for cell in &there {
        by_name.entry(cell.name.to_lowercase()).or_insert(cell);
    }
    let from = |part: CellRect| SheetImage::Sheet { texture, part };
    let (mut sources, mut added, mut parts) = (Vec::new(), Vec::new(), Vec::new());
    let mut names = HashSet::new();
    for place in wanted.into_iter().filter(|place| place.rect.width > 0 && place.rect.height > 0) {
        if let Some(cell) = by_name.get(&place.name.to_lowercase()) {
            sources.push(CellSource { name: cell.name.clone(), cell: cell.rect, image: from(place.rect) });
        } else if names.insert(place.name.to_lowercase()) {
            let scale = match settings.TextureViewerTwin_ScaleMode {
                1 => 1.0,
                2 => 0.5,
                _ => twin_scale_for(&high, &there, &place.name),
            };
            let size = |length: i32| ((f64::from(length) * scale).round_ties_even() as i32).max(1);
            let (width, height) = (size(place.rect.width), size(place.rect.height));
            added.push(Wanted { name: place.name, width, height });
            parts.push(place.rect);
        }
    }
    let may_grow = settings.TextureViewerImport_GrowSheet;
    let plan = plan(&words, &there, &added, (low.sheet.width, low.sheet.height), may_grow);
    let mut new = Vec::new();
    for (index, rect) in &plan.places {
        let (name, part) = (added[*index].name.clone(), parts[*index]);
        sources.push(CellSource { name: name.clone(), cell: *rect, image: from(part) });
        let is_half = rect.width < part.width;
        let shown = if is_half { part } else { *rect };
        let attributes = vec![
            ("half", if is_half { "1" } else { "0" }.to_owned()),
            ("originalWidth", shown.width.to_string()),
            ("originalHeight", shown.height.to_string()),
        ];
        new.push(NewCell { place: CellPlace { name, rect: *rect }, attributes });
    }
    if sources.is_empty() {
        let message = words.get("TEXVIEW_TexImport_Status_Nothing_Synced").to_string();
        return Ok(with_failed(ImportReport { message, ..ImportReport::default() }, plan.failed));
    }

    let names: Vec<_> = sources.iter().take(3).map(|cell| cell.name.as_str()).collect();
    let more = if sources.len() > 3 { format!(", ... ({})", sources.len()) } else { String::new() };
    let step = format!("{}: {}{more}", words.get("TEXVIEW_Layout_Step_Copy_To_Low"), names.join(", "));
    let sheets = vec![SheetCells { texture: low.sheet.texture, cells: sources, grow: plan.grow.map(whole) }];
    let new = NewCells { atlas: low.atlas, template, cells: new, grow: plan.grow, version };
    let report = import_cells(cx, view, Description::new(step.clone()), sheets, true, move |project, _| {
        // Nothing of the layout changes when it has all the cells
        if new.cells.is_empty() {
            return Ok(Vec::new());
        }
        new.action(project, view, &step)
    })?;
    Ok(with_failed(report, plan.failed))
}
