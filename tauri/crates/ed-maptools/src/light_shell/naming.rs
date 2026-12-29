//! A map chooses its number width and, in the older games, its B suffix
//! from the most common name pattern in its own assets.
use crate::transfer::{asset_map, map_pieces, piece_path, Piece};
use sb_contract::{
    AppError,
    ProjectType::{self, *},
    Result,
};
use sb_project::{project_model::ProjectModel, vfs::VfsPath};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use ts_rs::TS;

#[derive(Serialize, TS)]
pub struct ShellOptions {
    pub asset_map: String,
    pub number: String,
    pub digits: usize,
    pub stem: Option<String>,
    pub model: Option<String>,
    pub used: bool,
    pub template: Option<Template>,
    pub texture: Option<String>,
}

#[derive(Clone, Serialize, TS)]
pub struct Template {
    pub map: String,
    pub stem: String,
    pub vanilla: bool,
}

impl Template {
    pub fn path(&self, bank: &ProjectModel) -> Option<VfsPath> {
        piece_path(bank, &self.map, &self.stem)
    }
}

fn vanilla(game: ProjectType) -> Option<Template> {
    let (map, stem) = match game {
        ER => ("m31_00_00_00", "m31_00_00_00_000000"),
        DS3 => ("m30_00_00_00", "m30_00_00_00_999992"),
        SDT => ("m11_01_00_00", "m11_01_00_00_015094"),
        DS1 | DS1R => ("m18_01_00_00", "m9999B1A18"),
        _ => return None,
    };
    Some(Template { map: map.into(), stem: stem.into(), vanilla: true })
}

pub fn supported(game: ProjectType) -> bool {
    !matches!(game, DS2 | DS2S | Undefined)
}

fn shape<'a>(game: ProjectType, map: &str, names: impl Iterator<Item = &'a str>) -> Result<String> {
    if !supported(game) {
        return Err(AppError::refused("This game has no standalone map piece files"));
    }
    let mut groups: Vec<(&str, usize)> = vec![];
    let mut indices = BTreeMap::new();
    for name in names {
        let Some(piece) = Piece::parse(game, name) else { continue };
        let (prefix, suffix) = match game {
            DES | DS1 | DS1R => (&name[..1], &name[5..7]),
            _ => (&name[..name.len() - piece.number.len()], ""),
        };
        let key = (prefix.to_ascii_lowercase(), piece.number.len(), suffix);
        let i = *indices.entry(key).or_insert_with(|| {
            groups.push((name, 0));
            groups.len() - 1
        });
        groups[i].1 += 1;
    }
    // Stable tie: the first shape encountered in the locator wins.
    Ok(groups.into_iter().min_by_key(|&(_, count)| std::cmp::Reverse(count)).map(|(s, _)| s.to_owned()).unwrap_or_else(
        || match game {
            DS1 | DS1R => format!("m0000B0A{}", &map[1..3]),
            DES => "m0000b0".into(),
            _ => format!("{map}_000000"),
        },
    ))
}

pub fn plan(bank: &ProjectModel, map: &str, input: Option<String>) -> Result<(ShellOptions, Vec<Template>)> {
    let game = bank.descriptor.project_type;
    let map = asset_map(bank, map)?;
    let mut occupied = HashSet::new();
    let mut names: Vec<_> =
        map_pieces(bank, &map).map(|e| e.name.as_str()).filter(|s| occupied.insert(s.to_ascii_lowercase())).collect();
    let shape = shape(game, &map, names.iter().copied())?;
    let piece = Piece::parse(game, &shape).ok_or_else(|| AppError::invalid("Invalid map piece pattern"))?;
    let digits = piece.number.len();
    let number = match input {
        Some(s) => s,
        None => {
            let start = format!("9{}", "0".repeat(digits - 1));
            let (name, _) = piece.names(&map, &start).ok_or_else(|| AppError::invalid("Invalid shell number"))?;
            Piece::parse(game, &name)
                .and_then(|p| p.suggest(&map, |s| occupied.contains(&s.to_ascii_lowercase())))
                .unwrap_or_default()
        }
    };
    let (stem, model) = piece.names(&map, &number).unzip();
    let used = stem.as_ref().is_some_and(|s| occupied.contains(&s.to_ascii_lowercase()));
    let texture =
        crate::transfer::copies_textures(game).then(|| format!("{}_lightshell_black_a", map[..3].to_ascii_lowercase()));
    let mut candidates = Vec::new();
    if let Some(shell) = vanilla(game).filter(|s| s.path(bank).is_some_and(|p| bank.files.fs().exists(&p))) {
        candidates.push(shell);
    }
    names.sort_by_cached_key(|s| s.to_ascii_lowercase());
    for name in names.into_iter().take(40) {
        let t = Template { map: map.clone(), stem: name.into(), vanilla: false };
        if t.path(bank).is_some() {
            candidates.push(t);
        }
    }
    Ok((
        ShellOptions {
            asset_map: map,
            number,
            digits,
            stem,
            model,
            used,
            template: candidates.first().cloned(),
            texture,
        },
        candidates,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frequent_shape_breaks_ties_in_file_order_and_rejects_packed_maps() {
        let map = "m11_00_00_00";
        let list = ["m0012B1A11", "m0000B0A11", "m0001B0A11", "m0001B1A11"];
        assert_eq!(shape(DS1, map, list.into_iter()).unwrap(), list[0]);
        assert_eq!(shape(DS1R, map, list[..3].iter().copied()).unwrap(), list[1]);
        assert_eq!(shape(DES, map, std::iter::empty()).unwrap(), "m0000b0");
        assert_eq!(shape(ER, map, std::iter::empty()).unwrap(), "m11_00_00_00_000000");
        assert!(shape(DS2S, map, std::iter::empty()).is_err());
    }
}
