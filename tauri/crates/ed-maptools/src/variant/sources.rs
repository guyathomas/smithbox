//! An object may borrow textures from other objects or a map BXF. Resolve
//! the FLVER path first, then the shipped index in rank order. While copying,
//! open each binder at most once, even if it supplies several different sets.
use super::{fork::Binder, object, plan::Data};
use sb_assets::{
    tpf::{
        names::{is_tpf, texture_names},
        Texture,
    },
    Tpf,
};
use sb_containers::{read_file_with, unwrap_dcx, Bxf3Reader, Bxf4Reader};
use sb_contract::{AppError, Result, TaskContext};
use sb_project::locators::{resource_name, TextureIndex};
use sb_project::vfs::VfsPath;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Default)]
pub(super) struct Holders(HashMap<String, HashSet<String>>);

impl Holders {
    pub fn find(&mut self, data: &Data, key: &str, path: &str, warnings: &mut Vec<String>) -> Vec<String> {
        let mut sources = Vec::new();
        if let Some(other) = path.rsplit(['\\', '/']).skip(1).find_map(|s| data.layout.normalize(s).ok()) {
            let path = data.layout.model(&other);
            let held = self.0.entry(path.clone()).or_insert_with(|| {
                if !data.exists(&path) {
                    return HashSet::new();
                }
                let read = || -> Result<_> {
                    let bytes = data.read(&path)?;
                    let (raw, _) = unwrap_dcx(&bytes, &data.options)?;
                    let binder = Binder::read(&raw, &data.options)?;
                    Ok(object::own(&binder, &data.options)?
                        .map(|(tpf, _)| tpf.textures.into_iter().map(|t| t.name.to_ascii_lowercase()).collect())
                        .unwrap_or_default())
                };
                read().unwrap_or_else(|e| {
                    warnings.push(format!("{path}: {e}"));
                    HashSet::new()
                })
            });
            if held.contains(key) {
                sources.push(path)
            }
        }
        if let Some(index) = TextureIndex::of(data.model.descriptor.project_type) {
            let mut list: Vec<_> = index.find(&resource_name::normalize(key)).collect();
            list.sort_by_key(|c| c.rank);
            for item in list {
                let path = item.path.as_str();
                if !path.to_ascii_lowercase().contains("systex")
                    && data.exists(path)
                    && !sources.iter().any(|s| s.eq_ignore_ascii_case(path))
                {
                    sources.push(path.to_owned())
                }
            }
        }
        sources
    }
}

pub(super) struct Found {
    pub path: String,
    pub texture: Texture,
}

pub(super) fn read(
    cx: &TaskContext,
    data: &Data,
    sources: &BTreeMap<String, Vec<String>>,
) -> Result<BTreeMap<String, Found>> {
    let mut found = BTreeMap::<String, Found>::new();
    // A single read may find a fallback for a different texture. Its
    // directly named object must still get the first chance to supply it.
    let mut ranks = HashMap::<String, usize>::new();
    let mut visited = HashSet::new();
    let mut failures = Vec::new();
    for i in 0..sources.values().map(Vec::len).max().unwrap_or(0) {
        for (key, items) in sources {
            if ranks.get(key).is_some_and(|rank| *rank <= i) {
                continue;
            }
            let Some(path) = items.get(i) else { continue };
            if !visited.insert(path) {
                continue;
            }
            cx.check()?;
            let mut needed: HashMap<_, _> = sources
                .iter()
                .filter_map(|(k, list)| {
                    let rank = list.iter().position(|p| p == path)?;
                    ranks.get(k).is_none_or(|before| rank < *before).then(|| (k.clone(), rank))
                })
                .collect();
            let mut add = |bytes: &[u8]| -> Result<bool> {
                let (raw, _) = unwrap_dcx(bytes, &data.options)?;
                if is_tpf(&raw)
                    && texture_names(&raw)
                        .is_none_or(|names| names.iter().any(|name| needed.contains_key(&name.to_ascii_lowercase())))
                {
                    let (tpf, _) = read_file_with::<Tpf>(&raw, &data.options)?;
                    for texture in tpf.textures {
                        let name = texture.name.to_ascii_lowercase();
                        if let Some(rank) = needed.remove(&name) {
                            ranks.insert(name.clone(), rank);
                            found.insert(name, Found { path: path.clone(), texture });
                        }
                    }
                }
                Ok(needed.is_empty())
            };
            if let Err(e) = inspect(cx, data, path, &mut add) {
                cx.check()?;
                failures.push(format!("{path}: {e}"));
            }
        }
    }
    let missing = sources.keys().filter(|k| !found.contains_key(*k)).cloned().collect::<Vec<_>>();
    if !missing.is_empty() {
        let detail = failures.first().map(|e| format!(" ({e})")).unwrap_or_default();
        return Err(AppError::not_found(format!("Missing textures: {}{detail}", missing.join(", "))));
    }
    Ok(found)
}

fn inspect(cx: &TaskContext, data: &Data, path: &str, add: &mut impl FnMut(&[u8]) -> Result<bool>) -> Result<()> {
    let bytes = data.read(path)?;
    let path = VfsPath::new(path)?;
    if path.has_extension("bhd") {
        let file = path.file_name();
        let data_path = path.parent().join(&format!("{}bdt", &file[..file.len() - 3]))?;
        let body = data.model.files.fs().read(&data_path)?.to_vec();
        macro_rules! inspect {
            ($reader:ty) => {{
                let binder = <$reader>::new(&bytes, body, &data.options)?;
                for item in &binder.files {
                    cx.check()?;
                    if item.name.as_deref().is_some_and(|s| !s.to_ascii_lowercase().contains(".tpf")) {
                        continue;
                    }
                    if add(&binder.read_file(item)?)? {
                        break;
                    }
                }
            }};
        }
        if bytes.starts_with(b"BHF3") {
            inspect!(Bxf3Reader)
        } else {
            inspect!(Bxf4Reader)
        }
    } else {
        let (raw, _) = unwrap_dcx(&bytes, &data.options)?;
        if is_tpf(&raw) {
            add(&raw)?;
        } else {
            let binder = Binder::read(&raw, &data.options)?;
            for f in binder.files() {
                if f.name.as_deref().is_some_and(|s| !s.to_ascii_lowercase().contains(".tpf")) {
                    continue;
                }
                if add(&f.bytes)? {
                    break;
                }
            }
        }
    }
    Ok(())
}
