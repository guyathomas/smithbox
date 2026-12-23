//! Reads a map's navigation data as the game lays it out.

use std::sync::Arc;

use indexmap::IndexMap;
use sb_containers::binder::Bnd4;
use sb_containers::{dcx, read_file_with, ReadOptions};
use sb_havok::{HavokDocument, HavokProfile};
use sb_io::Result;
use sb_nav::{Nva, Nvc};

use super::{NavGameProfile, NavigationMap, NavmeshFile, NvcFile};

pub fn nva_path(map_id: &str, game: &NavGameProfile) -> String {
    format!("{}/{map_id}.nva.dcx", game.map_folder(map_id))
}

/// The binder of a map's navmesh files.
pub fn nvm_path(map_id: &str, game: &NavGameProfile) -> String {
    format!("{}/{map_id}.nvmhktbnd.dcx", game.map_folder(map_id))
}

pub fn nvc_path(name: &str) -> String {
    format!("/map/nvc/{name}.nvc.dcx")
}

/// Reads a map's NVA, navmesh files and the named NVC files. `read` gives a file of the game by its path, or `None` if it
/// has none. The result is `None` if the map has no NVA.
pub fn read(
    map_id: &str,
    profile: &'static HavokProfile,
    options: &ReadOptions,
    nvc_names: &[String],
    read: &dyn Fn(&str) -> Result<Option<Vec<u8>>>,
) -> Result<Option<NavigationMap>> {
    let game = NavGameProfile::of_havok(profile);
    let Some(nva) = read(&nva_path(map_id, game))? else { return Ok(None) };
    let (nva, _) = read_file_with::<Nva>(&nva, options)?;

    let mut files = IndexMap::new();
    if let Some(binder) = read(&nvm_path(map_id, game))? {
        for file in read_file_with::<Bnd4>(&binder, options)?.0.files {
            let (bytes, _) = dcx::unwrap_dcx(&file.bytes, options)?;
            let name = file_stem(file.name.as_deref().unwrap_or_default());
            let document = Arc::new(HavokDocument::read(&bytes, profile, None)?);
            let navmesh = NavmeshFile { binder_id: Some(file.id), ..NavmeshFile::new(name, document)? };
            files.insert(name.to_owned(), navmesh);
        }
    }

    let mut nvcs = Vec::new();
    for name in nvc_names {
        if let Some(nvc) = read(&nvc_path(name))? {
            nvcs.push(NvcFile { name: name.clone(), nvc: read_file_with::<Nvc>(&nvc, options)?.0 });
        }
    }
    Ok(Some(NavigationMap::new(map_id, nva, files, nvcs, game)))
}

/// The name of a file in a binder, without its folder and extension.
pub(crate) fn file_stem(path: &str) -> &str {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// Those of the NVC files' names (e.g. m60_33_41_00_m60_33_42_00) that name the map, on either side.
pub fn nvc_names_for<'a>(map_id: &str, names: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let is_of_map = |name: &&str| name.len() == 25 && (name.starts_with(map_id) || name.ends_with(map_id));
    names.into_iter().filter(is_of_map).collect()
}

#[cfg(test)]
mod tests {
    /// Binders have Windows paths, which .NET on Linux doesn't split, so the fixtures have none.
    #[test]
    fn file_stem() {
        let names =
            [r"N:\GR\data\map\m10_00_00_00\n010000_001000.hkx", "map/m10/n010000_001000.hkx", "n010000_001000", ""];
        assert_eq!(names.map(super::file_stem), ["n010000_001000", "n010000_001000", "n010000_001000", ""]);
    }
}
