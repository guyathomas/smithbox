use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sb_contract::{AppError, Changes, DocId, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_settings::{Localization, Settings};
use sb_texture::{decode_dds, get_dds_bytes, write_image_file, ExportFormat};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::bank::{is_unsaved, sheet_in, LayoutBank};
use super::document::Element;
use super::edit::{
    add_next, change_cells, container_for, create_layout, delete_selected, draw, generate, grid_from_selected, select,
    selected, CellChange, CellGrid, EditLayout, Edited,
};
use super::geometry::{check, Issue};
use super::icons::cell_uses;
use super::layout::{cells_of, is_half, number, place_of, places_of, rect_of, LayoutSource};
use super::{cells, twin};
use crate::bank::TextureBank;
use crate::edit::{history, OfView, TextureViews};
use crate::transfer::{cannot_write, cut, safe_name, unique, CellRect};

pub fn register(r: &mut Registry) {
    r.query("texture/layout/state", state);
    r.query("texture/layout/uses", |project, args: OfView| cell_uses(project, args.view));
    r.query("texture/layout/grid", |project, args: OfGrid| grid_from_selected(project, args.view, args.grid));
    r.edit("texture/layout/select", |project, args: OfCells| select(project, args.view, &args.cells));
    r.edit("texture/layout/create", |project, args: OfView| {
        run(project, args.view, |project| create_layout(project, args.view).map(Some))
    });
    r.edit("texture/layout/add-next", |project, args: OfView| {
        run(project, args.view, |project| add_next(project, args.view))
    });
    r.edit("texture/layout/draw", |project, args: DrawCell| {
        run(project, args.view, |project| draw(project, args.view, args.rect))
    });
    r.edit("texture/layout/generate", |project, args: OfGrid| {
        run(project, args.view, |project| generate(project, args.view, &args.grid))
    });
    r.edit("texture/layout/delete", |project, args: OfView| {
        run(project, args.view, |project| delete_selected(project, args.view))
    });
    r.edit("texture/layout/change", |project, args: ChangeCells| {
        run(project, args.view, |project| change_cells(project, args.view, &args.cells, &args.change))
    });
    r.task("texture/layout/export", |cx, args: OfView| export_selected(&cx, args.view));
    r.task("texture/layout/replace", |cx, args: CellImages| {
        cells::replace_selected(&cx, args.view, Path::new(&args.path))
    });
    r.task("texture/layout/replace-folder", |cx, args: CellImages| {
        cells::replace_from_folder(&cx, args.view, Path::new(&args.path))
    });
    r.task("texture/layout/insert", |cx, args: InsertCells| {
        let files: Vec<_> = args.files.into_iter().map(PathBuf::from).collect();
        cells::insert_images(&cx, args.view, &files)
    });
    r.task("texture/layout/low", |cx, args: OfView| twin::low_sheet(&cx, args.view));
    r.task("texture/layout/copy-to-low", |cx, args: OfCells| twin::copy_to_low(&cx, args.view, &args.cells));
}

/// Cells of the sheet that a view shows.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfLayoutCells")]
pub struct OfCells {
    pub view: u32,
    pub cells: Vec<u32>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfCellGrid")]
pub struct OfGrid {
    pub view: u32,
    pub grid: CellGrid,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct DrawCell {
    pub view: u32,
    pub rect: CellRect,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ChangeCells {
    pub view: u32,
    pub cells: Vec<u32>,
    pub change: CellChange,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct CellImages {
    pub view: u32,
    /// An image, or a folder with images.
    pub path: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct InsertCells {
    pub view: u32,
    pub files: Vec<String>,
}

/// The layout of the sheet that a view shows. It changes with the selection of the view, and with its documents.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LayoutState {
    /// Null when the view shows no texture.
    pub sheet: Option<SheetInfo>,
    pub layout: Option<LayoutInfo>,
    /// There is no layout, but one can be made.
    pub can_create: bool,
    /// The one of the TPF and the one of the layout, or of the binder that could have it.
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct SheetInfo {
    pub texture: u32,
    pub name: String,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct LayoutInfo {
    pub file: String,
    pub source: LayoutPlace,
    /// Why it can't be edited.
    pub problem: Option<String>,
    pub unsaved: bool,
    pub cells: Vec<CellInfo>,
    /// In the order of the cells. The first is the one whose fields are shown.
    pub selected: Vec<u32>,
    pub issues: Vec<IssueInfo>,
}

/// Where a layout is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind")]
pub enum LayoutPlace {
    Binder {
        path: String,
    },
    /// It comes with Smithbox.
    Bundled,
    /// In the project's own folder for those.
    Project,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct CellInfo {
    pub id: u32,
    pub name: String,
    pub rect: CellRect,
    /// Null when it doesn't say.
    pub half: Option<bool>,
    /// The width and height it is shown with, when it has them.
    pub original: Option<(i32, i32)>,
}

/// Something that is wrong with a layout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct IssueInfo {
    /// The end of the key of its text, `TEXVIEW_Layout_Check_...`.
    pub kind: String,
    pub message: String,
    pub cells: Vec<u32>,
}

/// Does an edit in the history of a view. Null when there was nothing to do.
fn run(
    project: &mut Project,
    view: u32,
    action: impl FnOnce(&Project) -> Result<Option<EditLayout>>,
) -> Result<Option<Changes>> {
    project.parts.get::<TextureViews>()?.get(view)?;
    // Before the action is made, or it takes a value that is only shown for the old one
    project.take_back()?;
    let action = action(project)?;
    action.map(|action| project.execute(history(view), Box::new(action))).transpose()
}

fn state(project: &Project, args: OfView) -> Result<LayoutState> {
    let Some(sheet) = sheet_in(project, args.view)? else { return Ok(LayoutState::default()) };
    let tpf = project.parts.get::<TextureBank>()?.texture(sheet.texture)?.container.doc;
    let info = SheetInfo { texture: sheet.texture, name: sheet.name.clone(), width: sheet.width, height: sheet.height };
    // Loaded a moment after the textures
    let Ok(bank) = project.parts.get::<LayoutBank>() else {
        return Ok(LayoutState { sheet: Some(info), docs: vec![tpf], ..LayoutState::default() });
    };
    let Some(found) = bank.atlas_of(&sheet.entry, &sheet.name) else {
        let beside = bank.beside(&sheet.entry).map(|container| container.doc);
        return Ok(LayoutState {
            sheet: Some(info),
            layout: None,
            can_create: container_for(project, &sheet)?.is_some(),
            docs: [tpf].into_iter().chain(beside).collect(),
        });
    };
    let ids: Vec<_> = cells_of(found.atlas).map(|cell| cell.id).collect();
    let size = (number(found.atlas, "width"), number(found.atlas, "height"));
    let issue = |Issue { kind, message, cells }: Issue| IssueInfo {
        kind: kind.to_owned(),
        message,
        cells: cells.into_iter().map(|index| ids[index]).collect(),
    };
    let issues = check(&places_of(found.atlas), size, sheet.width, sheet.height);
    let layout = LayoutInfo {
        file: found.layout.file_name().to_owned(),
        source: match (&found.container.entry, &found.layout.source) {
            (Some(entry), _) => LayoutPlace::Binder { path: entry.path.as_str().to_owned() },
            (None, LayoutSource::File(_)) => LayoutPlace::Bundled,
            (None, _) => LayoutPlace::Project,
        },
        problem: found.layout.problem.clone(),
        unsaved: is_unsaved(project, found.container.doc),
        cells: cells_of(found.atlas).map(info_of).collect(),
        selected: selected(project, args.view, &sheet, found.atlas).iter().map(|cell| cell.id).collect(),
        issues: issues.into_iter().map(issue).collect(),
    };
    let docs = vec![tpf, found.container.doc];
    Ok(LayoutState { sheet: Some(info), layout: Some(layout), can_create: false, docs })
}

fn info_of(cell: &Element) -> CellInfo {
    let original = cell.has("originalWidth");
    CellInfo {
        id: cell.id,
        name: place_of(cell).name,
        rect: rect_of(cell),
        half: cell.has("half").then(|| is_half(cell)),
        original: original.then(|| (number(cell, "originalWidth"), number(cell, "originalHeight"))),
    }
}

/// Writes each selected cell as a PNG file into the export folder of the settings. Gives the line for the user.
fn export_selected(cx: &TaskContext, view: u32) -> Result<String> {
    let words = cx.shared().get::<Localization>();
    let settings: Arc<Settings> = cx.shared().get();
    let folder = PathBuf::from(&settings.texture_viewer.TextureViewerToolbar_ExportTextureLocation);
    if folder.as_os_str().is_empty() || !folder.is_dir() {
        return Err(AppError::invalid(words.get("TEXVIEW_TexExport_Log_Export_Dir_Not_Set")));
    }
    let (tpf, texture, cells) = cx.read(|project| {
        let edited = Edited::shown(project, view)?;
        let found = project.parts.get::<TextureBank>()?.texture(edited.sheet.texture)?;
        let cells: Vec<_> = edited.selected.iter().map(|cell| place_of(cell)).collect();
        Ok((found.tpf.tpf.clone(), found.texture.clone(), cells))
    })?;
    let failed = |error: sb_texture::TextureError| AppError::invalid(error.0);
    let image = decode_dds(&get_dds_bytes(Some(&tpf), &texture)?).map_err(failed)?;
    let (mut names, mut count) = (HashSet::new(), 0);
    for (index, cell) in cells.iter().enumerate() {
        cx.progress(index, cells.len())?;
        // Nothing of it is on the sheet
        let Some(part) = cut(&image, cell.rect) else { continue };
        let file = folder.join(unique(&mut names, &safe_name(cells::stem(&cell.name)), ".png"));
        let data = write_image_file(&part, ExportFormat::Png).map_err(failed)?;
        std::fs::write(&file, data).map_err(|error| cannot_write(&file, &error))?;
        count += 1;
    }
    let folder = folder.to_string_lossy();
    Ok(words.format("TEXVIEW_Layout_Status_Exported", &[&count, &folder.as_ref()]))
}
