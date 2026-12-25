//! Images into cells of sheets. Which cells a sheet has is known by its caller: the layouts, the icons of items, or a movie.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use sb_contract::{Action, AppError, Description, ErrorCode, Project, Result, TaskContext};
use sb_edit::{Compound, Edit};
use sb_settings::Localization;
use sb_texture::{decode_dds, grow, patch, CellImage, CellPatch, Image, TextureError};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::import::{failure, file_name, read_image, Counts};
use super::ImportReport;
use crate::bank::TextureBank;
use crate::edit::{changes_of, check_editable, history, EditTextures, TextureField, TextureViews};

/// A rectangle on a sheet, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct CellRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// What comes into a cell. It is scaled to the size of the cell.
#[derive(Debug, Clone)]
pub enum SheetImage {
    File(PathBuf),
    /// A part of another sheet, or of the same one as it was before.
    Sheet {
        texture: u32,
        part: CellRect,
    },
}

#[derive(Debug, Clone)]
pub struct CellSource {
    /// For messages.
    pub name: String,
    pub cell: CellRect,
    pub image: SheetImage,
}

/// The new images of one sheet.
#[derive(Debug, Clone)]
pub struct SheetCells {
    /// Each sheet is there once.
    pub texture: u32,
    pub cells: Vec<CellSource>,
    /// The size to make the sheet first. What is on it stays in its place.
    pub grow: Option<(usize, usize)>,
}

/// Puts images into cells of sheets, and leaves everything else on them as it is. All of it is one step, with the actions that
/// `more` makes for the sheets that worked, such as new cells of a layout. With `all_or_nothing` nothing is done when one of the
/// sheets fails.
pub fn import_cells(
    cx: &TaskContext,
    view: u32,
    step: Description,
    sheets: Vec<SheetCells>,
    all_or_nothing: bool,
    more: impl FnOnce(&Project, &[u32]) -> Result<Vec<Box<dyn Action>>>,
) -> Result<ImportReport> {
    let words = cx.shared().get::<Localization>();
    let mut counts = Counts::new(sheets.len());
    let mut failed = Vec::new();
    let mut done = Vec::new();
    let mut others = HashMap::new();
    for (index, sheet) in sheets.into_iter().enumerate() {
        cx.progress(index, counts.files)?;
        let (name, before) = bytes_of(cx, sheet.texture)?;
        cx.message(name.clone());
        match patched(cx, &sheet, &before, &mut others, &words) {
            Ok(after) => done.push((sheet.texture, name, before, after)),
            Err(error) if error.code == ErrorCode::Cancelled => return Err(error),
            Err(error) => failed.push(error.message),
        }
    }
    cx.progress(counts.files, counts.files)?;
    let report = |counts: Counts, applied, failed: Vec<String>| match all_or_nothing && !failed.is_empty() {
        true => ImportReport { applied: 0, files: counts.files, message: failed.join("\n"), failed },
        false => counts.report(&words, applied, failed),
    };
    if done.is_empty() || all_or_nothing && !failed.is_empty() {
        return Ok(report(counts, 0, failed));
    }

    let applied = cx.uncancellable().edit(|project| {
        project.parts.get::<TextureViews>()?.get(view)?;
        project.take_back()?;
        let bank = project.parts.get::<TextureBank>()?;
        let (mut changes, mut applied) = (Vec::new(), Vec::new());
        for (texture, name, before, after) in done {
            // It can have been removed or edited meanwhile
            let found = bank.texture(texture).ok().filter(|found| Arc::ptr_eq(&found.texture.bytes, &before));
            let Some(found) = found else {
                failed.push(words.format("TEXVIEW_TexImport_Cells_Changed", &[&name]));
                continue;
            };
            changes.extend(changes_of(texture, found.texture, vec![TextureField::Bytes(after)])?);
            applied.push(texture);
        }
        if applied.is_empty() || all_or_nothing && !failed.is_empty() {
            return Ok(0);
        }
        let mut actions = more(project, &applied)?;
        if let Some(action) = EditTextures::some(view, step.name.clone(), changes) {
            actions.insert(0, Box::new(action));
        }
        if !actions.is_empty() {
            project.execute(history(view), Box::new(Compound::new(step, actions)))?;
        }
        Ok(applied.len())
    })?;
    counts.kept = 0;
    Ok(report(counts, applied, failed))
}

/// The name and the image of a sheet that can be edited.
fn bytes_of(cx: &TaskContext, texture: u32) -> Result<(String, Arc<[u8]>)> {
    cx.read(|project| {
        let found = project.parts.get::<TextureBank>()?.texture(texture)?;
        check_editable(project, &found.tpf.tpf)?;
        Ok((found.texture.name.clone(), found.texture.bytes.clone()))
    })
}

/// The sheet with its new images. The error has the line for the user.
fn patched(
    cx: &TaskContext,
    sheet: &SheetCells,
    before: &Arc<[u8]>,
    others: &mut HashMap<u32, Image>,
    words: &Localization,
) -> Result<Arc<[u8]>> {
    let failed = |error: TextureError| AppError::invalid(error.0);
    let mut patches = Vec::new();
    for source in &sheet.cells {
        cx.check()?;
        let image = match &source.image {
            SheetImage::File(file) => {
                cx.message(file_name(file));
                let image =
                    read_image(file).map_err(|error| AppError::invalid(failure(words, file, &error.message)))?;
                CellImage::File { bytes: image.0, extension: image.1 }
            }
            SheetImage::Sheet { texture, part } => {
                if !others.contains_key(texture) {
                    others.insert(*texture, decode_dds(&bytes_of(cx, *texture)?.1).map_err(failed)?);
                }
                match cut(&others[texture], *part) {
                    Some(image) => CellImage::Pixels(image),
                    // Nothing of it is on the sheet
                    None => continue,
                }
            }
        };
        let CellRect { x, y, width, height } = source.cell;
        patches.push(CellPatch { name: source.name.clone(), x, y, width, height, image });
    }
    let grown = sheet.grow.map(|(width, height)| grow(before, width, height)).transpose().map_err(failed)?;
    let start = grown.as_ref().map_or(&before[..], |grown| &grown.dds);
    if patches.is_empty() {
        return Ok(start.into());
    }
    Ok(patch(start, &patches).map_err(failed)?.dds.into())
}

/// The part of a sheet that is on it.
pub(crate) fn cut(sheet: &Image, part: CellRect) -> Option<Image> {
    let range = |start: i32, length: i32, end: usize| {
        let last = i64::from(start) + i64::from(length);
        start.max(0) as usize..last.clamp(0, end as i64) as usize
    };
    let columns = range(part.x, part.width, sheet.width());
    let rows = range(part.y, part.height, sheet.height());
    sheet.crop(columns, rows).ok()
}
