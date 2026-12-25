//! The icons of Dark Souls II, each of which has a file (`IconManager.GetDirectLayouts`). Layouts say which number and type a file
//! is for: those of Smithbox, and those of the project over them. A file that no layout describes has the type of its folder.

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use rayon::prelude::*;
use sb_contract::{AppError, InFile, ProjectType, Result, TaskContext};
use sb_project::project_model::{FileEntry, FileKind, ProjectModel};
use sb_project::vfs::VfsPath;

use crate::bank::Reader;
use crate::layouts::layout::{cells_of, rect_of, Layout, LayoutSource};
use crate::layouts::loading::{bundled_files, project_folder};
use crate::transfer::CellRect;

/// By the type and the number.
pub type DirectIcons = HashMap<(String, i64), DirectIcon>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectIcon {
    /// Of the TPF, as the layout has it.
    pub path: String,
    /// `None` for a layout without a cell, which shows nothing. Without a width it is all of the texture.
    pub cell: Option<(String, CellRect)>,
    /// Where the layout is from, for the user.
    pub layout: String,
}

/// Whether the icons of the game have a file each.
pub fn is_direct(game: ProjectType) -> bool {
    matches!(game, ProjectType::DS2 | ProjectType::DS2S)
}

/// The first number in the name of a file.
fn number(name: &str) -> Option<i64> {
    let start = name.find(|character: char| character.is_ascii_digit())?;
    let digits = &name[start..];
    digits[..digits.find(|character: char| !character.is_ascii_digit()).unwrap_or(digits.len())].parse().ok()
}

pub fn read(cx: &TaskContext) -> Result<DirectIcons> {
    let (reader, game, textures) = cx.read(|project| {
        let model = project.parts.get::<ProjectModel>()?;
        let textures = model.locator.list(FileKind::Textures).to_vec();
        Ok((Reader::new(project)?, model.descriptor.project_type, textures))
    })?;
    let log = |name: &str, error: &AppError| {
        tracing::error!("{} {error}", reader.words.format("REND_Shoebox_Layout_Load_Failed", &[&name]));
    };

    let folder = project_folder(game)?;
    let own = reader.files.project().list(&folder).unwrap_or_default().into_iter().filter(|entry| !entry.is_folder);
    let mut own: Vec<_> = own.map(|entry| folder.join(&entry.name)).collect::<Result<_>>()?;
    own.retain(|path| path.has_extension("layout"));
    own.sort_by(|a, b| a.key().cmp(b.key()));
    let own = own.into_par_iter().map(|path| {
        let data = reader.files.project().read(&path).map(|data| data.to_vec());
        (path.file_name().to_owned(), LayoutSource::Project, data)
    });
    let bundled = bundled_files(game).unwrap_or_else(|error| {
        log("Icon Layouts", &error);
        Vec::new()
    });
    let bundled = bundled.into_par_iter().map(|path| {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let data = std::fs::read(&path).in_file(&path);
        (name, LayoutSource::File(path), data)
    });
    let read = own.chain(bundled).filter(|(name, ..)| number(name).is_some()).map(|(name, source, data)| {
        cx.check()?;
        let origin = if source == LayoutSource::Project { "project layout" } else { "bundled layout" };
        let layout = data.and_then(|data| Layout::read(name.clone(), source, data));
        Ok(match layout {
            Ok(layout) => Some(icon_of(&layout, &name, origin)),
            Err(error) => {
                log(&name, &error);
                None
            }
        })
    });

    let mut icons = IndexMap::new();
    for ((kind, name), icon) in read.collect::<Result<Vec<_>>>()?.into_iter().flatten() {
        let Some(id) = number(&name) else { continue };
        icons.entry((kind, id)).or_insert(icon);
    }
    add_files(&mut icons, &textures);
    Ok(icons.into_iter().collect())
}

/// Its type with the name of the file, and the icon.
fn icon_of(layout: &Layout, name: &str, origin: &str) -> ((String, String), DirectIcon) {
    let atlas = layout.atlases().next();
    let get = |attribute: &str| atlas.and_then(|atlas| atlas.get(attribute)).unwrap_or_default();
    let cell = atlas.and_then(|atlas| cells_of(atlas).next());
    let cell = cell.map(|cell| (cell.get("name").unwrap_or_default(), rect_of(cell)));
    let icon = DirectIcon { path: get("imagePath"), cell, layout: format!("{origin} {name}") };
    ((get("type"), name.to_owned()), icon)
}

/// Those that no layout describes, in the folders of those that one does.
fn add_files(icons: &mut IndexMap<(String, i64), DirectIcon>, textures: &[FileEntry]) {
    let mut covered = HashSet::new();
    let mut folders = HashMap::<String, IndexMap<String, usize>>::new();
    for ((kind, _), icon) in icons.iter() {
        let Ok(path) = VfsPath::new(&icon.path) else { continue };
        if icon.path.is_empty() {
            continue;
        }
        *folders.entry(path.parent().key().to_owned()).or_default().entry(kind.clone()).or_default() += 1;
        covered.insert(path);
    }
    // The type that most have. The first one counts when there are several
    let kinds: HashMap<_, _> = folders
        .into_iter()
        .filter_map(|(folder, kinds)| Some((folder, kinds.into_iter().rev().max_by_key(|(_, count)| *count)?.0)))
        .collect();
    for entry in textures {
        let kind = kinds.get(entry.path.parent().key());
        let (Some(kind), Some(id)) = (kind, number(&entry.name)) else { continue };
        if &*entry.extension != "tpf" || covered.contains(&entry.path) {
            continue;
        }
        icons.entry((kind.clone(), id)).or_insert_with(|| DirectIcon {
            path: entry.path.as_str().to_owned(),
            cell: Some((format!("ICON_{id}.png"), CellRect { x: 0, y: 0, width: 0, height: 0 })),
            layout: "generated from the icon folder".to_owned(),
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_first_number_of_a_name_counts() {
        assert_eq!(super::number("ic_0050370000"), Some(50_370_000));
        assert_eq!(super::number("ei_0010_2.layout"), Some(10));
        assert_eq!(super::number("none"), None);
    }
}
