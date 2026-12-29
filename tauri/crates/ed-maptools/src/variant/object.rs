//! Object binders keep collision, animations and model data together. A newly
//! introduced TPF occupies the first free ID from 100, in binder order.
use super::fork::{self, Binder, Names};
use super::names;
use ed_texture::bank::{is_tpf_name, Container};
use sb_assets::{tpf::Texture, Tpf};
use sb_containers::{read_file_with, unwrap_dcx, write_file, BinderFile, DcxType, ReadOptions};
use sb_contract::{AppError, Result};
use std::collections::{BTreeMap, HashMap, HashSet};

pub(super) struct TextureCopy {
    pub old: String,
    pub new: String,
    pub data: Option<Texture>,
    pub keep: bool,
}

fn rename(path: &str, old: &str, new: &str) -> String {
    let mut changed = names::replace(path, old, new);
    if old.len() == 7 && old[..3] != new[..3] {
        changed = names::replace(&changed, &format!("\\{}\\", &old[..3]), &format!("\\{}\\", &new[..3]));
    }
    if changed.to_ascii_lowercase().ends_with(".edge") {
        changed = names::replace(&changed, &format!("e{}.edge", &old[1..]), &format!("e{}.edge", &new[1..]));
    }
    changed
}

pub(super) fn own(binder: &Binder, options: &ReadOptions) -> Result<Option<(Tpf, DcxType)>> {
    Ok(binder
        .files()
        .iter()
        .find(|f| fork::is(f, ".tpf"))
        .map(|f| read_file_with::<Tpf>(&f.bytes, options))
        .transpose()?)
}

fn add(binder: &mut Binder, name: &str, requests: &[TextureCopy], options: &ReadOptions) -> Result<()> {
    let (mut tpf, mode) = match own(binder, options)? {
        Some(tpf) => tpf,
        None => {
            let src = requests
                .iter()
                .find_map(|r| r.data.as_ref())
                .ok_or_else(|| AppError::invalid("No object texture to copy"))?;
            let encoding = if matches!(binder, Binder::Three(_)) { 2 } else { 1 };
            (Tpf { platform: src.platform, encoding, ..Tpf::default() }, DcxType::None)
        }
    };
    for request in requests {
        let mut next = if let Some(texture) = &request.data {
            texture.clone()
        } else {
            let texture = tpf
                .textures
                .iter_mut()
                .find(|t| t.name.eq_ignore_ascii_case(&request.old))
                .ok_or_else(|| AppError::not_found(format!("No texture named {}", request.old)))?;
            if !request.keep {
                texture.name = request.new.clone();
                continue;
            }
            texture.clone()
        };
        next.name = request.new.clone();
        tpf.textures.push(next);
    }
    let bytes = write_file(&tpf, mode)?;
    let files = binder.files_mut();
    if let Some(file) = files.iter_mut().find(|f| fork::is(f, ".tpf")) {
        file.bytes = bytes;
        return Ok(());
    }
    let model = files
        .iter()
        .find(|f| fork::is(f, ".flver"))
        .ok_or_else(|| AppError::invalid("The object binder has no FLVER"))?;
    let path = model.name.as_deref().unwrap_or_default();
    let folder = &path[..path.rfind(['\\', '/']).map_or(0, |i| i + 1)];
    let mut id = 100;
    while files.iter().any(|f| f.id == id) {
        id += 1;
    }
    let index = files.iter().position(|f| f.id > id).unwrap_or(files.len());
    let file = BinderFile::new(model.flags, id, Some(format!("{folder}{name}.tpf")), bytes);
    files.insert(index, file);
    Ok(())
}

pub(super) fn fork(
    data: &[u8],
    old: &str,
    new: &str,
    materials: &Names,
    requests: &[TextureCopy],
    options: &ReadOptions,
) -> Result<Vec<u8>> {
    let (raw, mode) = unwrap_dcx(data, options)?;
    let mut binder = Binder::read(&raw, options)?;
    for f in binder.files_mut() {
        if let Some(path) = &mut f.name {
            *path = rename(path, old, new);
        }
        if !fork::is(f, ".tpf") {
            f.bytes = fork::rename_inner(&f.bytes, old, new, options, 1)?;
        }
    }
    let textures = requests.iter().map(|r| (r.old.to_ascii_lowercase(), r.new.clone())).collect::<Names>();
    if !materials.is_empty() || !textures.is_empty() {
        fork::retarget(&mut binder, materials, &textures, Some(new), options)?;
    }
    if !requests.is_empty() {
        add(&mut binder, new, requests, options)?;
    }
    binder.write(mode)
}

/// The texture bank mirrors a shift by name. Check that every such name still
/// identifies just the same texture in the open container before publication.
pub(super) struct Locations(HashMap<String, Location>);

struct Location {
    member: String,
    occurrence: usize,
    number: i32,
    index: usize,
}

// Texture Editor identifies a binder member by name and occurrence. Both
// names and numeric IDs can be reused, even together.
fn occurrence<'a>(counts: &mut HashMap<&'a str, usize>, name: &'a str) -> usize {
    let count = counts.entry(name).or_default();
    *count += 1;
    *count
}

impl Locations {
    pub fn verify(&self, container: &Container, expected: &HashMap<String, Texture>) -> Result<()> {
        let mut seen = HashSet::new();
        let mut counts = HashMap::new();
        for file in container.files() {
            let nth = occurrence(&mut counts, file.name.as_ref());
            let Some(tpf) = file.tpf() else { continue };
            for (index, texture) in tpf.tpf.textures.iter().enumerate() {
                let key = texture.name.to_ascii_lowercase();
                let Some(place) = self.0.get(&key) else { continue };
                let same = expected.get(&key).is_some_and(|before| {
                    before.name == texture.name
                        && before.platform == texture.platform
                        && before.format == texture.format
                        && before.r#type == texture.r#type
                        && before.mipmaps == texture.mipmaps
                        && before.flags1 == texture.flags1
                        && before.header == texture.header
                        && before.float_struct == texture.float_struct
                        && before.bytes == texture.bytes
                });
                if !same
                    || place.member.as_str() != file.name.as_ref()
                    || place.occurrence != nth
                    || place.number != file.number
                    || place.index != index
                    || !seen.insert(key)
                {
                    return Err(AppError::conflict(format!(
                        "Reload the object textures before shifting {}",
                        texture.name
                    )));
                }
            }
        }
        if seen.len() != self.0.len() {
            return Err(AppError::conflict("The open object textures have changed. Reload them before shifting."));
        }
        Ok(())
    }
}

pub(super) struct Replaced {
    pub bytes: Vec<u8>,
    pub before: Vec<Texture>,
    pub after: Vec<Texture>,
    pub locations: Locations,
}

/// All the named TPFs must be checked, even after every target has been
/// found. A second occurrence cannot stand in for a different missing name.
pub(super) fn replace(
    data: &[u8],
    replacements: &BTreeMap<String, Texture>,
    options: &ReadOptions,
) -> Result<Replaced> {
    let (raw, mode) = unwrap_dcx(data, options)?;
    let mut binder = Binder::read(&raw, options)?;
    let mut locations = HashMap::new();
    let mut counts = HashMap::new();
    let mut before = Vec::new();
    let mut after = Vec::new();
    for file in binder.files_mut() {
        let Some(member) = file.name.as_deref().filter(|name| is_tpf_name(name)) else { continue };
        let nth = occurrence(&mut counts, member);
        if file.bytes.is_empty() {
            continue;
        }
        let (mut tpf, compression) = read_file_with::<Tpf>(&file.bytes, options)?;
        let mut changed = Vec::new();
        for (index, texture) in tpf.textures.iter_mut().enumerate() {
            let key = texture.name.to_ascii_lowercase();
            let Some(new) = replacements.get(&key) else { continue };
            let place = Location { member: member.to_owned(), occurrence: nth, number: file.id, index };
            if locations.insert(key, place).is_some() {
                return Err(AppError::conflict(format!("Multiple object textures named {}", texture.name)));
            }
            let mut next = new.clone();
            next.name.clone_from(&texture.name);
            before.push(std::mem::replace(texture, next));
            changed.push(index);
        }
        if !changed.is_empty() {
            file.bytes = write_file(&tpf, compression)?;
            // The PC writer derives type and mip count from edited DDS data.
            // Undo must see the same values whether the editor was already
            // open or the user first opened it after the shift.
            let (saved, _) = read_file_with::<Tpf>(&file.bytes, options)?;
            for index in changed {
                let texture = saved
                    .textures
                    .get(index)
                    .filter(|t| t.name == tpf.textures[index].name)
                    .ok_or_else(|| AppError::conflict("The written object texture set changed"))?;
                after.push(texture.clone());
            }
        }
    }
    if let Some(name) = replacements.keys().find(|name| !locations.contains_key(*name)) {
        return Err(AppError::conflict(format!("Missing object texture {name}")));
    }
    Ok(Replaced { bytes: binder.write(mode)?, before, after, locations: Locations(locations) })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request(old: &str, new: &str, data: bool, keep: bool) -> TextureCopy {
        let data = data.then(|| {
            let mut texture =
                sb_containers::read_file::<Tpf>(include_bytes!("../../tests/fixtures/variant/tpf.before"))
                    .unwrap()
                    .0
                    .textures
                    .remove(0);
            texture.name = old.to_owned();
            texture
        });
        TextureCopy { old: old.into(), new: new.into(), data, keep }
    }
    #[test]
    fn original_object_references_keep_external_paths_and_rename_edges() {
        let requests = [
            request("o120045_a", "o990009_a", false, false),
            request("o120045_s", "o990009_s", false, true),
            request("stone_n", "o990009_stone_n", true, false),
        ];
        let materials = Names::from([("o120045_ice".into(), "o990009_Frost".into())]);
        let output = fork(
            include_bytes!("../../tests/fixtures/variant/object.before"),
            "o120045",
            "o990009",
            &materials,
            &requests,
            &ReadOptions::default(),
        )
        .unwrap();
        assert!(output == include_bytes!("../../tests/fixtures/variant/object.after"));
    }
    #[test]
    fn a_bnd3_object_with_no_tpf_gets_one_in_order() {
        let requests = [request("stone_a", "o9999_stone_a", true, false)];
        let output = fork(
            include_bytes!("../../tests/fixtures/variant/bare.before"),
            "o1101",
            "o9999",
            &Names::default(),
            &requests,
            &ReadOptions::default(),
        )
        .unwrap();
        assert!(output == include_bytes!("../../tests/fixtures/variant/bare.after"));
    }
}
