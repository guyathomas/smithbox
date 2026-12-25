//! The cells of sheets that no layout describes, such as those that a mod adds to Dark Souls III or Bloodborne
//! (`IconIndex.AddGeneratedSheets`). Their icons are numbered from the name of the sheet on.

use std::collections::HashSet;
use std::fmt::Write;

use ed_param::assets::IconConfiguration;
use sb_assets::Tpf;
use sb_contract::{ProjectType, Result};
use sb_texture::get_info;

use crate::layouts::layout::{sheet_of, Layout, LayoutSource};

/// `MENU_Icon_01002` is the sheet 2 of the block 1.
const START: &str = "MENU_Icon_";
/// How many cells a full sheet has in each direction.
const CELLS: i32 = 12;

struct Grid {
    /// The size of a cell in pixels.
    cell: i32,
    /// The number of the first icon by the block and the number of the sheet.
    first: fn(i32, i32) -> i32,
}

fn grid(game: ProjectType) -> Option<Grid> {
    match game {
        ProjectType::DS3 => Some(Grid { cell: 160, first: |block, sheet| block * 1000 + sheet * CELLS * CELLS }),
        ProjectType::BB => {
            Some(Grid { cell: 80, first: |block, sheet| block * 1000 + (sheet - 1).max(0) * CELLS * CELLS })
        }
        _ => None,
    }
}

/// The digits of the block and the number of the sheet.
fn numbers(sheet: &str) -> Option<(&str, i32)> {
    let digits = sheet.strip_prefix(START).filter(|digits| digits.len() == 5)?;
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some((&digits[..2], digits[2..].parse().ok()?))
}

/// Layouts for the sheets of a TPF that these don't describe. Each belongs to the configurations that list a sheet of its block, or
/// else to that of the items.
pub fn generate<'a>(
    game: ProjectType,
    tpf: &Tpf,
    known: impl Iterator<Item = &'a Layout>,
    groups: &[&IconConfiguration],
) -> Result<Vec<Layout>> {
    let Some(grid) = grid(game) else { return Ok(Vec::new()) };
    let known: HashSet<_> = known.flat_map(Layout::atlases).map(|atlas| sheet_of(atlas).to_lowercase()).collect();
    let mut layouts = Vec::new();
    for texture in &tpf.textures {
        let Some((block, sheet)) = numbers(&texture.name) else { continue };
        if known.contains(&texture.name.to_lowercase()) {
            continue;
        }
        let info = get_info(tpf, texture);
        let (columns, rows) = (CELLS.min(info.width / grid.cell), CELLS.min(info.height / grid.cell));
        if columns <= 0 || rows <= 0 {
            continue;
        }
        let start = format!("{START}{block}").to_lowercase();
        let is_of = |group: &&&IconConfiguration| {
            group.internal_files.iter().any(|file| file.to_lowercase().starts_with(&start))
        };
        let mut joined: Vec<_> = groups.iter().filter(is_of).map(|group| group.name.as_str()).collect();
        if joined.is_empty() {
            joined.extend(groups.iter().map(|group| group.name.as_str()).filter(|name| *name == "Item"));
        }

        let first = block.parse().map_or(0, |block| (grid.first)(block, sheet));
        let mut text = format!(r#"<TextureAtlas imagePath="{}.tif" type="{}">"#, texture.name, joined.join(","));
        for (row, column) in (0..rows).flat_map(|row| (0..columns).map(move |column| (row, column))) {
            // A narrow sheet is numbered as a full one
            let id = first + row * CELLS + column;
            let (x, y, size) = (column * grid.cell, row * grid.cell, grid.cell);
            let cell =
                format!(r#"<SubTexture name="ICON_{id:05}.png" x="{x}" y="{y}" width="{size}" height="{size}"/>"#);
            let _ = text.write_str(&cell);
        }
        text.push_str("</TextureAtlas>");
        layouts.push(Layout::read("generated grid".to_owned(), LayoutSource::Binder, text.into_bytes())?);
    }
    Ok(layouts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_of_sheets_have_five_digits() {
        assert_eq!(numbers("MENU_Icon_03012"), Some(("03", 12)));
        for name in ["MENU_Icon_3012", "MENU_Icon_030121", "menu_icon_03012", "MENU_Icon_0301a", "MENU_Icon_+3012"] {
            assert_eq!(numbers(name), None);
        }
    }

    #[test]
    fn each_block_begins_with_a_thousand() {
        let first = |game, block, sheet| (grid(game).unwrap().first)(block, sheet);
        assert_eq!([first(ProjectType::DS3, 1, 0), first(ProjectType::DS3, 1, 2)], [1000, 1288]);
        assert_eq!(
            [first(ProjectType::BB, 1, 0), first(ProjectType::BB, 1, 1), first(ProjectType::BB, 2, 3)],
            [1000, 1000, 2288]
        );
    }
}
