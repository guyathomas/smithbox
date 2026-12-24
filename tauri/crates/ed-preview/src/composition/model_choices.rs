//! The models that a project has, for a list to pick from. They come from its files, as the lists of aliases have only those that
//! someone gave a name.

use std::collections::HashSet;

use sb_contract::ProjectType;
use sb_io::encoding::to_lower_invariant;
use sb_project::locators::asset_map_id;
use sb_project::project_model::{AliasType, FileKind, ProjectModel};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelChoice {
    /// The name of the file, which previews load it by: `c1000`, `aeg099_001`, `m10_00_00_00_000100`.
    pub id: String,
    /// What a map calls it, which for that map piece is `m000100`.
    pub model_name: String,
    /// Empty if it has none.
    pub alias: String,
    pub tags: Vec<String>,
}

/// Only whole characters, not `c0000_l` and the like.
pub fn characters(model: &ProjectModel) -> Vec<ModelChoice> {
    let is_character = |name: &&str| {
        let digits = name.strip_prefix(['c', 'C']).unwrap_or_default();
        digits.len() == 4 && digits.bytes().all(|c| c.is_ascii_digit())
    };
    let names = names(model, FileKind::Characters).filter(is_character);
    choices(model, names, AliasType::Characters, str::to_owned)
}

pub fn assets(model: &ProjectModel) -> Vec<ModelChoice> {
    choices(model, names(model, FileKind::Assets), AliasType::Assets, str::to_owned)
}

/// Those that a map can use, which are in the folder of the map or, in Dark Souls, of its area. None for Dark Souls II, which has
/// those of a map in one archive.
pub fn map_pieces(model: &ProjectModel, map: &str) -> Vec<ModelChoice> {
    let game = model.descriptor.project_type;
    if map.is_empty() || matches!(game, ProjectType::DS2 | ProjectType::DS2S) {
        return Vec::new();
    }
    let Some(folder) = asset_map_id(model, map) else { return Vec::new() };
    let folder_end = format!("/{}", to_lower_invariant(&folder));
    // `m0000B0A10`
    let area = matches!(game, ProjectType::DS1 | ProjectType::DS1R)
        .then(|| map.get(1..3).map_or(String::new(), |area| format!("a{area}")));
    let files = model.locator.list(FileKind::MapPieces).iter();
    let names = files
        .filter(|file| to_lower_invariant(file.folder()).trim_end_matches('/').ends_with(&folder_end))
        .map(|file| file.name.as_str())
        .filter(|name| area.as_ref().is_none_or(|area| to_lower_invariant(name).ends_with(&to_lower_invariant(area))));
    choices(model, names, AliasType::MapPieces, |name| map_piece_model(game, &folder, name))
}

/// What a map calls the model in a file of a map piece. `folder` is the map whose folder it is in.
pub fn map_piece_model(game: ProjectType, folder: &str, file: &str) -> String {
    if matches!(game, ProjectType::DS1 | ProjectType::DS1R) {
        let is_area = |end: &[u8]| end[0] == b'A' && end[1..].iter().all(u8::is_ascii_digit);
        let start = file.len().checked_sub(3).filter(|start| is_area(&file.as_bytes()[*start..]));
        return file[..start.unwrap_or(file.len())].to_owned();
    }
    let number = file.split_at_checked(folder.len()).filter(|(start, _)| start.eq_ignore_ascii_case(folder));
    match number.and_then(|(_, rest)| rest.strip_prefix('_')) {
        Some(number) => format!("m{number}"),
        None => file.to_owned(),
    }
}

fn names(model: &ProjectModel, kind: FileKind) -> impl Iterator<Item = &str> {
    model.locator.list(kind).iter().map(|file| file.name.as_str())
}

/// Each once, though a file can be there several times: compressed and not, in the project and in the game.
fn choices<'a>(
    model: &ProjectModel,
    names: impl Iterator<Item = &'a str>,
    aliases: AliasType,
    model_name: impl Fn(&str) -> String,
) -> Vec<ModelChoice> {
    let mut known = HashSet::new();
    let mut names: Vec<_> = names.filter(|name| !name.is_empty() && known.insert(to_lower_invariant(name))).collect();
    // As .NET's OrdinalIgnoreCase, for which "_" comes after the letters
    names.sort_by_cached_key(|name| name.to_uppercase());
    let choice = |id: &str| {
        let model_name = model_name(id);
        // A map piece can have its alias by either name
        let alias = model.aliases.find(aliases, id).or_else(|| model.aliases.find(aliases, &model_name));
        ModelChoice {
            id: id.to_owned(),
            alias: alias.map(|alias| alias.name.clone()).unwrap_or_default(),
            tags: alias.map(|alias| alias.tags.clone()).unwrap_or_default(),
            model_name,
        }
    };
    names.into_iter().map(choice).collect()
}
