//! MSB placement comes from the map editor. The navigation crate can read the other files independently.

use sb_containers::{
    binder::{BinderFile, Bnd3, FileFlags},
    dcx, read_file_with, ReadOptions,
};
use sb_io::{Result, SoulsFile};
use sb_nav::{Mcg, Mcp, Nvm};

use super::{NvmMap, Part, Profile};

fn stem(file: &BinderFile) -> &str {
    let name = file.name.as_deref().unwrap_or_default().rsplit(['/', '\\']).next().unwrap_or_default();
    name.rsplit_once('.').map_or(name, |(n, _)| n)
}

fn is_nvm(file: &BinderFile) -> bool {
    file.name.as_deref().and_then(|name| name.rsplit_once('.')).is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("nvm"))
}

pub fn read_binder(binder: &Bnd3, options: &ReadOptions) -> Result<Vec<(String, Nvm)>> {
    let mut result = Vec::new();
    for file in &binder.files {
        if is_nvm(file) {
            result.push((stem(file).to_owned(), read_file_with::<Nvm>(&file.bytes, options)?.0));
        }
    }
    Ok(result)
}

pub fn read(
    map_id: &str,
    profile: Profile,
    options: &ReadOptions,
    read: impl Fn(&str) -> Result<Option<Vec<u8>>>,
    parts: impl FnOnce(&[u8]) -> Result<Vec<Part>>,
) -> Result<Option<NvmMap>> {
    let bytes = |path: &str| -> Result<Option<Vec<u8>>> {
        let mut file = read(path)?;
        if let Some(plain) = path.strip_suffix(".dcx").filter(|_| file.is_none()) {
            file = read(plain)?;
        }
        file.map(|data| dcx::unwrap_dcx(&data, options).map(|(b, _)| b.into_owned())).transpose()
    };
    let Some(binder) = bytes(&profile.binder_path(map_id))? else { return Ok(None) };
    let files = read_binder(&Bnd3::from_bytes(&binder)?, options)?;
    let parts = bytes(&profile.msb_path(map_id))?.as_deref().map(parts).transpose()?.unwrap_or_default();
    let mcp = bytes(&profile.mcp_path(map_id))?.as_deref().map(Mcp::from_bytes).transpose()?;
    let mcg = bytes(&profile.mcg_path(map_id))?.as_deref().map(Mcg::from_bytes).transpose()?;
    Ok(Some(NvmMap::build(map_id, profile, files, parts, mcp, mcg)))
}

/// Preserve untouched files byte-for-byte. Only re-sort if the existing binder was sorted.
pub fn update_binder(
    binder: &mut Bnd3,
    map: &NvmMap,
    edited: &[String],
    added: &[String],
    removed: &[String],
) -> Result<()> {
    let first = binder.files.iter().map(|f| f.id).min().unwrap_or_default();
    let template = binder.files.first();
    let flags = template.map_or(FileFlags::FLAG1, |f| f.flags);
    let folder = template.and_then(|f| f.name.as_deref()).map_or_else(
        || map.profile.binder_folder(&map.map_id),
        |s| s.get(..s.rfind(['/', '\\']).map_or(0, |i| i + 1)).unwrap_or_default().to_owned(),
    );
    let key = |f: &BinderFile| f.name.as_deref().unwrap_or_default().to_ascii_lowercase();
    let sorted = binder.files.windows(2).all(|pair| key(&pair[0]) <= key(&pair[1]));
    let contains = |list: &[String], name: &str| list.iter().any(|s| s.eq_ignore_ascii_case(name));
    let nvm = |name: &str| map.files.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, file)| file);
    let mut files = Vec::with_capacity(binder.files.len() + added.len());
    for f in &binder.files {
        if !is_nvm(f) {
            files.push(f.clone());
            continue;
        }
        let name = stem(f);
        if contains(removed, name) {
            continue;
        }
        let mut copy = f.clone();
        if contains(edited, name) && !contains(added, name) {
            if let Some(nvm) = nvm(name) {
                copy.bytes = nvm.to_bytes()?;
            }
        }
        files.push(copy);
    }
    for name in added {
        if files.iter().any(|f| is_nvm(f) && stem(f).eq_ignore_ascii_case(name)) {
            continue;
        }
        if let Some(nvm) = nvm(name) {
            files.push(BinderFile::new(flags, -1, Some(format!("{folder}{name}.nvm")), nvm.to_bytes()?));
        }
    }
    if !added.is_empty() || !removed.is_empty() {
        if sorted {
            files.sort_by_cached_key(key)
        }
        for (i, f) in files.iter_mut().enumerate() {
            f.id = first.wrapping_add(i as i32);
        }
    }
    binder.files = files;
    Ok(())
}
