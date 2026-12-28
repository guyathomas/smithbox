//! The byte-level AEG fork. Preserve all unedited file data, even a material or
//! texture path which happens to contain the model's name.
use super::names;
use crate::transfer::rename::replace_stem;
use sb_assets::{Flver2, Tpf};
use sb_containers::{compress, read_file_with, unwrap_dcx, write_file, BinderFile, Bnd3, Bnd4, DcxType, ReadOptions};
use sb_contract::{AppError, Result};
use std::collections::BTreeMap;

pub(super) type Names = BTreeMap<String, String>;

pub(super) enum Binder {
    Three(Bnd3),
    Four(Bnd4),
}
impl Binder {
    pub fn read(raw: &[u8], options: &ReadOptions) -> Result<Self> {
        match raw.get(..4) {
            Some(b"BND3") => Ok(Self::Three(read_file_with(raw, options)?.0)),
            Some(b"BND4") => Ok(Self::Four(read_file_with(raw, options)?.0)),
            _ => Err(AppError::invalid("Expected a model binder")),
        }
    }
    pub fn files(&self) -> &[BinderFile] {
        match self {
            Self::Three(b) => &b.files,
            Self::Four(b) => &b.files,
        }
    }
    pub fn files_mut(&mut self) -> &mut Vec<BinderFile> {
        match self {
            Self::Three(b) => &mut b.files,
            Self::Four(b) => &mut b.files,
        }
    }
    pub fn write(&self, mode: DcxType) -> Result<Vec<u8>> {
        Ok(match self {
            Self::Three(b) => write_file(b, mode)?,
            Self::Four(b) => write_file(b, mode)?,
        })
    }
}

pub(super) fn is(file: &BinderFile, suffix: &str) -> bool {
    file.name.as_ref().is_some_and(|n| n.to_ascii_lowercase().ends_with(suffix))
}
fn restore(original: &[u8], output: &mut [u8], needle: &[u8]) {
    if needle.is_empty() {
        return;
    }
    let mut start = 0;
    while let Some(index) = original[start..].windows(needle.len()).position(|v| v == needle) {
        let at = start + index;
        start = at + needle.len();
        output[at..start].copy_from_slice(needle);
    }
}
fn patch(raw: &[u8], old: &str, new: &str, options: &ReadOptions) -> Result<Vec<u8>> {
    let mut result = raw.to_vec();
    replace_stem(&mut result, old, new, false);
    if raw == result || !raw.starts_with(b"FLVER\0") {
        return Ok(result);
    }
    let (flver, _) = read_file_with::<Flver2>(raw, options)?;
    let mut paths = std::collections::BTreeSet::new();
    for m in &flver.materials {
        paths.insert(m.mtd.as_str());
        paths.extend(m.textures.iter().map(|t| t.path.as_str()));
    }
    for path in paths {
        if !path.to_ascii_lowercase().contains(old) {
            continue;
        }
        let utf16 = path.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
        restore(raw, &mut result, &utf16);
        if path.is_ascii() {
            restore(raw, &mut result, path.as_bytes());
        } else {
            let sjis = sb_io::encoding::encode_shift_jis(path);
            restore(raw, &mut result, &sjis);
        }
    }
    Ok(result)
}

pub(super) fn rename_inner(data: &[u8], old: &str, new: &str, options: &ReadOptions, depth: usize) -> Result<Vec<u8>> {
    if depth > 24 {
        return Err(AppError::invalid("Too many nested model binders"));
    }
    let (raw, compression) = unwrap_dcx(data, options)?;
    if raw.starts_with(b"BND3") || raw.starts_with(b"BND4") {
        let mut binder = Binder::read(&raw, options)?;
        for f in binder.files_mut() {
            if let Some(path) = &mut f.name {
                *path = names::replace(path, old, new);
            }
            f.bytes = rename_inner(&f.bytes, old, new, options, depth + 1)?;
        }
        return binder.write(compression);
    }
    let bytes = patch(&raw, old, new, options)?;
    Ok(if raw.as_ref() == bytes {
        data.to_vec()
    } else if compression == DcxType::None {
        bytes
    } else {
        compress(&bytes, compression)?
    })
}

pub(super) fn tpf(data: &[u8], old: &str, new: &str, options: &ReadOptions) -> Result<Vec<u8>> {
    let (mut file, compression) = read_file_with::<Tpf>(data, options)?;
    for texture in &mut file.textures {
        texture.name = names::replace(&texture.name, old, new)
    }
    Ok(write_file(&file, compression)?)
}

/// The map is keyed by the lower-case stem, with the exact new spelling as value.
pub(super) fn retarget(
    binder: &mut Binder,
    materials: &Names,
    textures: &Names,
    object: Option<&str>,
    options: &ReadOptions,
) -> Result<()> {
    for file in binder.files_mut().iter_mut().filter(|f| is(f, ".flver")) {
        let (mut model, mode) = read_file_with::<Flver2>(&file.bytes, options)?;
        let mut changed = false;
        for material in &mut model.materials {
            let old = names::stem(&material.mtd);
            if let Some(new) = materials.get(&old.to_ascii_lowercase()) {
                let start = material.mtd.rfind(['\\', '/']).map_or(0, |i| i + 1);
                material.mtd.replace_range(start..start + old.len(), new);
                changed = true;
            } else if object.is_none() {
                // AET textures follow a forked MATBIN. An object can reference
                // an independent texture in any of its materials.
                continue;
            }
            for tex in &mut material.textures {
                if let Some(name) = object {
                    if let Some(new) = textures.get(&names::stem(&tex.path).to_ascii_lowercase()) {
                        tex.path = names::object_path(&tex.path, new, name);
                        changed = true;
                    }
                } else if let Some(old) = names::container(&tex.path) {
                    if let Some(new) = textures.get(&old) {
                        tex.path = names::retarget(&tex.path, &old, new);
                    }
                }
            }
        }
        if changed {
            file.bytes = write_file(&model, mode)?;
        }
    }
    Ok(())
}

pub(super) fn geometry(
    data: &[u8],
    old: &str,
    new: &str,
    materials: &Names,
    textures: &Names,
    options: &ReadOptions,
) -> Result<Vec<u8>> {
    let bytes = rename_inner(data, old, new, options, 0)?;
    if materials.is_empty() {
        return Ok(bytes);
    }
    let (raw, compression) = unwrap_dcx(&bytes, options)?;
    let mut binder = Binder::read(&raw, options)?;
    retarget(&mut binder, materials, textures, None, options)?;
    binder.write(compression)
}

pub(super) fn models(binder: &Binder, options: &ReadOptions) -> Result<Vec<Flver2>> {
    binder
        .files()
        .iter()
        .filter(|f| is(f, ".flver"))
        .map(|f| Ok(read_file_with::<Flver2>(&f.bytes, options)?.0))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn linked_asset_files() {
        let before = include_bytes!("../../tests/fixtures/variant/aeg.before");
        let options = ReadOptions::default();
        let old = "aeg001_379";
        let new = "aeg999_045";
        let unchanged = geometry(before, old, new, &Names::default(), &Names::default(), &options).unwrap();
        assert!(unchanged == include_bytes!("../../tests/fixtures/variant/aeg.renamed"));
        let names = Names::from([("aeg001_379_ice".into(), "AEG999_045_Stone".into())]);
        let containers = Names::from([("aet012_343".into(), "aet998_777".into())]);
        let actual = geometry(before, old, new, &names, &containers, &options).unwrap();
        assert!(actual == include_bytes!("../../tests/fixtures/variant/aeg.after"));
        let bytes =
            tpf(include_bytes!("../../tests/fixtures/variant/tpf.before"), "aet012_343", "aet998_777", &options)
                .unwrap();
        assert!(bytes == include_bytes!("../../tests/fixtures/variant/tpf.after"));
    }
}
