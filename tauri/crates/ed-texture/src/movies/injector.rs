//! Adds an icon for an item by its number (`ItemIconInjectorTool.cs`): the image goes into a cell of the icon sheets and of their
//! low ones, and the movies with the icon's page show it. All of it is one step.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use sb_contract::{Action, AppError, Changes, Description, DocId, ErrorCode, Part, Project, Result, TaskContext};
use sb_edit::Edit;
use sb_settings::{Localization, Settings};
use sb_texture::is_editable;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::bank::{add, generation, movies, open as open_movie, parse as parse_movie, MovieBank};
use super::edit::EditMovies;
use super::icons::{describe, icon_name, inject, mentions_icons, pages, parse, Page, PAGE_SIZE};
use super::movie::Movie;
use crate::bank::{open, Reader, TextureBank};
use crate::edit::history;
use crate::layouts::bank::{sheet, tpf_of, FoundAtlas, LayoutBank, LayoutContainer, Sheet};
use crate::layouts::cells::{plan, whole, NewCell, NewCells, Wanted};
use crate::layouts::document::Element;
use crate::layouts::geometry::{free_spot, twin_scale_for, CellPlace};
use crate::layouts::layout::{cells_of, place_of, places_of, sheet_of};
use crate::layouts::twin::find_for;
use crate::transfer::{import_cells, CellSource, ImportReport, SheetCells, SheetImage};

/// The movies with pages of item icons.
#[derive(Debug, Default)]
pub struct IconMovies(Option<Vec<(DocId, Vec<Page>)>>);

impl Part for IconMovies {}

/// Finds the movies with pages of item icons, and opens them. Only the first time: which movies have pages doesn't change.
pub fn scan(cx: &TaskContext) -> Result<bool> {
    let (reader, entries, generation) = cx.read(|project| {
        let is_known = project.parts.get::<IconMovies>()?.0.is_some();
        let entries = if is_known { Vec::new() } else { movies(project)?.to_vec() };
        Ok((Reader::new(project)?, entries, generation(project)?))
    })?;
    if entries.is_empty() {
        return cx
            .read(|project| Ok(project.parts.get::<IconMovies>()?.0.as_ref().is_some_and(|found| !found.is_empty())));
    }
    // One that can't be read has no pages. Opening it says why
    let read = |entry| -> Result<Option<_>> {
        cx.check()?;
        let entry: sb_project::project_model::FileEntry = entry;
        let Ok(Some(data)) = reader.files.fs().try_read(&entry.path) else { return Ok(None) };
        let is_plain = !matches!(data.get(..3), Some(b"CFX" | b"CWS" | b"DCX"));
        if is_plain && !mentions_icons(&data) {
            return Ok(None);
        }
        let Ok((movie, compression)) = parse_movie(&reader, &entry.path, &data) else { return Ok(None) };
        let has_pages = !pages(&Movie::new(movie.clone())).is_empty();
        Ok(has_pages.then_some((entry, movie, compression)))
    };
    let found = entries.into_par_iter().map(read).collect::<Result<Vec<_>>>()?;
    let mut docs = Vec::new();
    for (entry, movie, compression) in found.into_iter().flatten() {
        let path = entry.path.clone();
        let doc = match add(cx, entry, movie, compression, generation)? {
            Some(doc) => doc,
            None => open_movie(cx, &path)?,
        };
        docs.push((path, doc));
    }
    docs.sort_by(|a, b| a.0.key().cmp(b.0.key()));
    cx.edit(|project| {
        let bank = project.parts.get::<MovieBank>()?;
        let pages_of = |(_, doc): (_, DocId)| Some((doc, pages(&bank.movie(doc).ok()?.movie)));
        let found: Vec<_> = docs.into_iter().filter_map(pages_of).filter(|(_, pages)| !pages.is_empty()).collect();
        let has_some = !found.is_empty();
        project.parts.get_mut::<IconMovies>()?.0 = Some(found);
        Ok(has_some)
    })
}

/// What there is for an icon. It changes with its documents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ItemIconState {
    /// The name of its cell.
    pub name: String,
    pub movies: Vec<ItemIconMovie>,
    /// The pages that the movies have. A page has a thousand icons.
    pub pages: Vec<i32>,
    /// Those with icons first.
    pub sheets: Vec<ItemIconSheet>,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ItemIconMovie {
    pub name: String,
    pub has_page: bool,
    pub shows: bool,
}

/// A sheet with icons of items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ItemIconSheet {
    /// Its layout.
    pub atlas: u32,
    pub name: String,
    pub icons: usize,
    /// It has a cell for the icon.
    pub has_icon: bool,
}

/// The sheets with icons of items: the high ones in a binder.
fn sheets(project: &Project) -> Result<Vec<(FoundAtlas<'_>, String, usize)>> {
    let bank = project.parts.get::<LayoutBank>()?;
    let is_one = |container: &&LayoutContainer| container.entry.is_some() && !container.is_low();
    let mut sheets = Vec::new();
    for container in bank.containers().iter().filter(is_one) {
        for layout in &container.layouts {
            for atlas in layout.atlases() {
                let icons = cells_of(atlas).filter(|cell| icon_of(cell).is_some()).count();
                if icons > 0 {
                    sheets.push((FoundAtlas { container, layout, atlas }, sheet_of(atlas), icons));
                }
            }
        }
    }
    // Others only have an icon among many cells
    sheets.sort_by_cached_key(|(found, name, icons)| (!has_mostly_icons(found.atlas, *icons), name.to_lowercase()));
    Ok(sheets)
}

fn has_mostly_icons(atlas: &Element, icons: usize) -> bool {
    icons * 2 >= cells_of(atlas).count()
}

fn icon_of(cell: &Element) -> Option<(i32, bool)> {
    parse(&cell.get("name").unwrap_or_default())
}

fn cell_for(atlas: &Element, id: i32) -> Option<&Element> {
    cells_of(atlas).find(|cell| icon_of(cell) == Some((id, false)))
}

/// What a new icon is like: the last one of the size that most have.
fn template(atlas: &Element) -> Option<&Element> {
    let is_icon = |cell: &&Element| {
        let rect = place_of(cell).rect;
        icon_of(cell).is_some_and(|(_, is_placeholder)| !is_placeholder) && rect.width > 0 && rect.height > 0
    };
    // In the order of the first cell of each size
    let mut sizes: Vec<((i32, i32), usize, &Element)> = Vec::new();
    for cell in cells_of(atlas).filter(is_icon) {
        let rect = place_of(cell).rect;
        match sizes.iter_mut().find(|(size, ..)| *size == (rect.width, rect.height)) {
            Some((_, count, last)) => (*count, *last) = (*count + 1, cell),
            None => sizes.push(((rect.width, rect.height), 1, cell)),
        }
    }
    let most = sizes.iter().map(|(_, count, _)| *count).max()?;
    sizes.into_iter().find(|(_, count, _)| *count == most).map(|(.., last)| last)
}

/// `None` before [`scan`], and for a game without such movies.
pub fn state(project: &Project, id: i32) -> Result<Option<ItemIconState>> {
    let found = project.parts.get::<IconMovies>()?.0.as_ref().filter(|found| !found.is_empty());
    let Some(found) = found else { return Ok(None) };
    let bank = project.parts.get::<MovieBank>()?;
    let mut movies = Vec::new();
    for (doc, pages) in found {
        let open = bank.movie(*doc)?;
        let (has_page, shows) = describe(&open.movie, pages, id);
        movies.push(ItemIconMovie { name: open.entry.name.clone(), has_page, shows });
    }
    let all: BTreeSet<_> = found.iter().flat_map(|(_, pages)| pages.iter().map(|page| page.page)).collect();
    let sheets = sheets(project).unwrap_or_default();
    let mut docs: BTreeSet<_> = found.iter().map(|(doc, _)| *doc).collect();
    docs.extend(sheets.iter().map(|(found, ..)| found.container.doc));
    let sheet = |(found, name, icons): (FoundAtlas, String, usize)| ItemIconSheet {
        atlas: found.atlas.id,
        name,
        icons,
        has_icon: cell_for(found.atlas, id).is_some(),
    };
    Ok(Some(ItemIconState {
        name: icon_name(id),
        movies,
        pages: all.into_iter().collect(),
        sheets: sheets.into_iter().map(sheet).collect(),
        docs: docs.into_iter().collect(),
    }))
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct AddItemIcon {
    pub view: u32,
    pub id: i32,
    /// Null only puts the icon that a sheet has into the movies.
    pub image: Option<String>,
    /// The layout of the sheet for a new cell. Null takes the first one with room for it.
    pub atlas: Option<u32>,
}

/// A step for all movies with the icon's page, and lines about them for the user.
fn movie_edits(project: &Project, id: i32, step: &str) -> Result<(Option<EditMovies>, Vec<String>)> {
    let words = project.shared.get::<Localization>();
    let bank = project.parts.get::<MovieBank>()?;
    let (mut changes, mut already, mut skipped) = (Vec::new(), 0, Vec::new());
    for (doc, pages) in project.parts.get::<IconMovies>()?.0.iter().flatten() {
        let open = bank.movie(*doc)?;
        if !pages.iter().any(|page| page.page == id / PAGE_SIZE) {
            continue;
        }
        match inject(&open.movie, id) {
            Ok(Some(change)) => changes.push((*doc, change)),
            Ok(None) => already += 1,
            Err(problem) => skipped.push(format!("{} ({problem})", open.entry.name)),
        }
    }
    let mut lines = vec![words.format("TEXVIEW_IconInjector_Status_Movies", &[&changes.len(), &already])];
    if !skipped.is_empty() {
        lines.push(words.format("TEXVIEW_IconInjector_Status_Skipped", &[&skipped.join(", ")]));
    }
    lines.push(words.get("TEXVIEW_IconInjector_Status_Save").to_string());
    Ok(((!changes.is_empty()).then(|| EditMovies::new(step, changes)), lines))
}

/// One sheet with the image in a cell of it.
struct Target {
    cells: SheetCells,
    new: Option<NewCells>,
    name: String,
}

/// Adds the icon. The report says what each movie got.
pub fn add_icon(cx: &TaskContext, args: &AddItemIcon) -> Result<ImportReport> {
    let id = args.id;
    if !(0..100_000).contains(&id) {
        return Err(AppError::invalid("Icons have the numbers 0 to 99999"));
    }
    scan(cx)?;
    let words = cx.shared().get::<Localization>();
    let step = format!("{}: {}", words.get("TEXVIEW_IconInjector_Header"), icon_name(id));
    let Some(image) = args.image.as_ref().map(PathBuf::from) else {
        let (changes, lines) = cx.edit(|project| {
            project.take_back()?;
            let (edit, lines) = movie_edits(project, id, &step)?;
            let run = |edit| project.execute(history(args.view), Box::new(edit));
            Ok((edit.map(run).transpose()?, lines))
        })?;
        let applied = changes.map_or(0, |changes: Changes| changes.docs.len());
        return Ok(ImportReport { applied, message: lines.join("\n"), ..ImportReport::default() });
    };

    let existing = cx.read(|project| {
        let sheets = sheets(project)?.into_iter();
        let with_it = sheets.filter(|(found, ..)| cell_for(found.atlas, id).is_some());
        Ok(with_it.map(|(found, name, _)| (found.atlas.id, name)).collect::<Vec<_>>())
    })?;
    let sheets = if existing.is_empty() { vec![pick(cx, args.atlas)?] } else { existing };
    let mut targets: Vec<Target> = Vec::new();
    let mut known = HashSet::new();
    for (atlas, name) in sheets {
        for target in targets_of(cx, id, &image, atlas, &name)? {
            if known.insert(target.cells.texture) {
                targets.push(target);
            }
        }
    }

    let written = |target: &Target| format!("{}{}", target.name, if target.new.is_some() { "+" } else { "" });
    let names: Vec<_> = targets.iter().map(written).collect();
    let (cells, new): (Vec<_>, Vec<_>) = targets.into_iter().map(|target| (target.cells, target.new)).unzip();
    let mut lines = vec![words.format("TEXVIEW_IconInjector_Status_Cells", &[&names.join(", ")])];
    let report = import_cells(cx, args.view, Description::new(step.clone()), cells, true, |project, _| {
        let mut actions: Vec<Box<dyn Action>> = Vec::new();
        for new in new.into_iter().flatten() {
            actions.extend(new.action(project, args.view, &step)?);
        }
        let (edit, more) = movie_edits(project, id, &step)?;
        lines.extend(more);
        actions.extend(edit.map(|edit| Box::new(edit) as Box<dyn Action>));
        Ok(actions)
    })?;
    match report.applied {
        0 => Ok(report),
        _ => Ok(ImportReport { message: lines.join("\n"), ..report }),
    }
}

/// The sheet for a new cell: the one the user wants, or else the first one with room for it.
fn pick(cx: &TaskContext, wanted: Option<u32>) -> Result<(u32, String)> {
    let words = cx.shared().get::<Localization>();
    let sheets = cx.read(|project| {
        let sheet = |(found, name, icons): (FoundAtlas, String, usize)| {
            (found.atlas.id, name, has_mostly_icons(found.atlas, icons))
        };
        Ok(sheets(project)?.into_iter().map(sheet).collect::<Vec<_>>())
    })?;
    if let Some((atlas, name, _)) = sheets.iter().find(|(atlas, ..)| Some(*atlas) == wanted) {
        return Ok((*atlas, name.clone()));
    }
    for (atlas, name, _) in sheets.iter().filter(|(.., has_icons)| *has_icons) {
        let sheet = match sheet_for(cx, *atlas, name) {
            Err(error) if error.code == ErrorCode::Cancelled => return Err(error),
            sheet => sheet,
        };
        let Ok(sheet) = sheet else { continue };
        let has_room = cx.read(|project| {
            let atlas = project.parts.get::<LayoutBank>()?.atlas(*atlas)?.atlas;
            let Some(size) = template(atlas).map(|cell| place_of(cell).rect) else { return Ok(false) };
            let taken: Vec<_> = places_of(atlas).into_iter().map(|cell| cell.rect).collect();
            Ok(free_spot(&taken, size.width, size.height, sheet.width, sheet.height).is_some())
        })?;
        if has_room {
            return Ok((*atlas, name.clone()));
        }
    }
    // None has, so the first one has to grow
    let first = sheets.into_iter().next();
    let first = first.ok_or_else(|| AppError::refused(words.get("TEXVIEW_IconInjector_No_Sheets")))?;
    Ok((first.0, first.1))
}

/// The texture of a sheet that can be edited. Opens its TPF.
fn sheet_for(cx: &TaskContext, atlas: u32, name: &str) -> Result<Sheet> {
    let words = cx.shared().get::<Localization>();
    let missing = || AppError::refused(words.format("TEXVIEW_IconInjector_No_Texture", &[&name]));
    let tpf = cx.read(|project| tpf_of(project, project.parts.get::<LayoutBank>()?.atlas(atlas)?.container))?;
    let doc = open(cx, &tpf.ok_or_else(missing)?.path).map_err(|error| match error.code {
        ErrorCode::Cancelled => error,
        _ => missing().with_details(error.message),
    })?;
    cx.read(|project| {
        let container = project.parts.get::<TextureBank>()?.container(doc)?;
        let content = container.tpfs().next().map(|(_, content)| content);
        let content = content.filter(|content| is_editable(Some(&content.tpf))).ok_or_else(missing)?;
        let wanted = name.to_lowercase();
        let texture = content.textures().find(|(_, texture)| texture.name.to_lowercase() == wanted);
        sheet(project, texture.ok_or_else(missing)?.0)
    })
}

/// The cell for the icon on a sheet and on its low one: the one that is there, or a new one like the others.
fn targets_of(cx: &TaskContext, id: i32, image: &Path, atlas: u32, name: &str) -> Result<Vec<Target>> {
    let words = cx.shared().get::<Localization>();
    let high = sheet_for(cx, atlas, name)?;
    let low = match find_for(cx, atlas, name.to_owned())? {
        None => None,
        Some(Ok(low)) => Some(low),
        Some(Err(problem)) => return Err(AppError::refused(problem)),
    };
    let may_grow = cx.shared().get::<Settings>().texture_viewer.TextureViewerImport_GrowSheet;
    cx.read(|project| {
        let bank = project.parts.get::<LayoutBank>()?;
        let found = bank.atlas(atlas)?;
        if !found.layout.is_editable() {
            return Err(AppError::refused(words.format("TEXVIEW_IconInjector_Read_Only", &[&name])));
        }
        let extension = |cell: Option<&Element>, other: &str| {
            let name = cell.and_then(|cell| cell.get("name"));
            let name = name.as_deref().unwrap_or(other);
            name.rfind('.').map_or(String::new(), |dot| name[dot..].to_owned())
        };
        let target = |sheet: &Sheet, atlas: &Element, wanted: Option<(Wanted, Option<u32>, Vec<_>)>| {
            let source = |name: &str, cell| CellSource {
                name: name.to_owned(),
                cell,
                image: SheetImage::File(image.to_owned()),
            };
            let (cells, grow, new) = match wanted {
                None => {
                    let place = cell_for(atlas, id).map(place_of).expect("the caller looked");
                    (vec![source(&place.name, place.rect)], None, None)
                }
                Some((wanted, template, attributes)) => {
                    let wanted = [wanted];
                    let plan = plan(&words, &places_of(atlas), &wanted, (sheet.width, sheet.height), may_grow);
                    let Some((_, rect)) = plan.places.first().copied() else {
                        return Err(AppError::refused(plan.failed.join("\n")));
                    };
                    let place = CellPlace { name: wanted[0].name.clone(), rect };
                    let source = source(&place.name, rect);
                    let cells = vec![NewCell { place, attributes }];
                    let new = NewCells { atlas: atlas.id, template, cells, grow: plan.grow, version: bank.version() };
                    (vec![source], plan.grow.map(whole), Some(new))
                }
            };
            let cells = SheetCells { texture: sheet.texture, cells, grow };
            Ok(Target { cells, new, name: sheet.name.clone() })
        };

        let there = cell_for(found.atlas, id);
        let like = template(found.atlas);
        let Some(size) = there.or(like).map(|cell| place_of(cell).rect) else {
            return Err(AppError::refused(words.format("TEXVIEW_IconInjector_No_Template", &[&name])));
        };
        let own_name = match there {
            Some(cell) => place_of(cell).name,
            None => format!("{}{}", icon_name(id), extension(like, ".png")),
        };
        let wanted = there.is_none().then(|| {
            let wanted = Wanted { name: own_name.clone(), width: size.width, height: size.height };
            (wanted, like.map(|cell| cell.id), Vec::new())
        });
        let mut targets = vec![target(&high, found.atlas, wanted)?];

        let Some(low) = low else { return Ok(targets) };
        let atlas = bank.atlas(low.atlas)?.atlas;
        let wanted = cell_for(atlas, id).is_none().then(|| {
            let scale = twin_scale_for(&places_of(found.atlas), &places_of(atlas), &own_name);
            let scaled = |length: i32| ((f64::from(length) * scale).round_ties_even() as i32).max(1);
            let (width, height) = (scaled(size.width), scaled(size.height));
            let is_half = width < size.width;
            let original = if is_half { (size.width, size.height) } else { (width, height) };
            let attributes = vec![
                ("half", if is_half { "1" } else { "0" }.to_owned()),
                ("originalWidth", original.0.to_string()),
                ("originalHeight", original.1.to_string()),
            ];
            let like = template(atlas).or_else(|| cells_of(atlas).last());
            let name = format!("{}{}", icon_name(id), extension(like, &own_name));
            (Wanted { name, width, height }, like.map(|cell| cell.id), attributes)
        });
        targets.push(target(&low.sheet, atlas, wanted)?);
        Ok(targets)
    })
}
