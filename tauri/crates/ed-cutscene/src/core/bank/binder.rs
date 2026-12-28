//! The binder of a cutscene: an MQB, the Havok files of the cuts, and in some games files that aren't edited here.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use indexmap::IndexMap;
use sb_containers::{dcx, decrypt_regulation, read_file_with, BinderFile, Bnd3, Bnd4, DcxType, Game, ReadOptions};
use sb_contract::{AppError, Result};
use sb_io::SoulsFile;
use sb_scripts::mqb::Mqb;

use crate::core::paths::{havok_key, replace_folder};

/// A BND3 or BND4, whichever it is.
pub(super) enum AnyBinder {
    Bnd3(Bnd3),
    Bnd4(Bnd4),
}

/// The Havok files of a binder by their keys, without their compression.
pub(super) type HavokEntries = IndexMap<String, (Arc<[u8]>, DcxType)>;

/// What this editor read or last wrote. Share the large clip buffers with
/// the document and keep the baked bytes for clips with camera keys.
#[derive(Debug)]
pub(super) struct Stored {
    mqb_name: String,
    mqb: Arc<[u8]>,
    paths: HashMap<String, String>,
    pub havok: HavokEntries,
    pub keys: Option<Arc<[u8]>>,
}

impl AnyBinder {
    /// Old versions of the C# Smithbox encrypted cutscenes when they saved them, and the game can't read those. The last
    /// answer says whether this is one.
    pub fn read(data: &[u8], game: Game, options: &ReadOptions) -> Result<(Self, DcxType, bool)> {
        let unpacked = dcx::unwrap_dcx(data, options);
        if let Ok((raw, compression)) = &unpacked {
            if raw.starts_with(b"BND4") {
                return Ok((Self::Bnd4(read_file_with(raw, options)?.0), *compression, false));
            }
            if raw.starts_with(b"BND3") {
                return Ok((Self::Bnd3(read_file_with(raw, options)?.0), *compression, false));
            }
        }
        if matches!(game, Game::Ds3 | Game::Er | Game::Nr | Game::Ac6) {
            let (binder, compression) = decrypt_regulation(data, game, options)?;
            return Ok((Self::Bnd4(binder), compression, true));
        }
        unpacked?;
        Err(AppError::refused("The file is neither a BND3 nor a BND4."))
    }

    fn files(&self) -> &[BinderFile] {
        match self {
            Self::Bnd3(binder) => &binder.files,
            Self::Bnd4(binder) => &binder.files,
        }
    }

    pub fn files_mut(&mut self) -> &mut Vec<BinderFile> {
        match self {
            Self::Bnd3(binder) => &mut binder.files,
            Self::Bnd4(binder) => &mut binder.files,
        }
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        Ok(match self {
            Self::Bnd3(binder) => binder.to_bytes(),
            Self::Bnd4(binder) => binder.to_bytes(),
        }?)
    }

    pub fn mqb(&self, options: &ReadOptions) -> Result<Mqb> {
        let entry = self.files().iter().find(|entry| is_mqb(entry)).ok_or_else(no_mqb)?;
        let (raw, _) = dcx::unwrap_dcx(&entry.bytes, options)?;
        Ok(read_file_with::<Mqb>(&raw, options)?.0)
    }

    pub fn stored(&self, havok: HavokEntries, keys: Option<Arc<[u8]>>) -> Result<Stored> {
        let entry = self.files().iter().find(|entry| is_mqb(entry)).ok_or_else(no_mqb)?;
        let paths = self.files().iter().filter_map(|file| Some((key_of(file)?, name_of(file).to_owned()))).collect();
        Ok(Stored { mqb_name: name_of(entry).to_owned(), mqb: Arc::from(&*entry.bytes), paths, havok, keys })
    }

    pub fn havok(&self, options: &ReadOptions) -> Result<HavokEntries> {
        let mut havok = IndexMap::new();
        for entry in self.files() {
            if let Some(key) = key_of(entry) {
                let (raw, compression) = dcx::unwrap_dcx(&entry.bytes, options)?;
                havok.insert(key, (Arc::from(&*raw), compression));
            }
        }
        Ok(havok)
    }
}

fn no_mqb() -> AppError {
    AppError::refused("The binder has no MQB.")
}

fn name_of(entry: &BinderFile) -> &str {
    entry.name.as_deref().unwrap_or_default()
}

fn has_extension(entry: &BinderFile, extension: &str) -> bool {
    let name = name_of(entry);
    let start = name.len().checked_sub(extension.len());
    start.and_then(|start| name.get(start..)).is_some_and(|end| end.eq_ignore_ascii_case(extension))
}

fn is_mqb(entry: &BinderFile) -> bool {
    has_extension(entry, ".mqb")
}

/// Of an entry with a Havok file of a cut.
fn key_of(entry: &BinderFile) -> Option<String> {
    has_extension(entry, ".hkx").then(|| havok_key(name_of(entry))).flatten()
}

/// Where the name of a file begins in its path.
fn file_start(path: &str) -> usize {
    path.rfind(['\\', '/']).map_or(0, |slash| slash + 1)
}

/// Makes the entries of a binder those of a cutscene. The binder can be one of another cutscene: then folders and files that
/// are named after that get the new name. What isn't edited here stays, and so does a Havok file that is the same.
pub(super) fn rebuild(
    entries: &mut Vec<BinderFile>,
    cutscene: &str,
    mqb: Vec<u8>,
    havok: &HavokEntries,
    options: &ReadOptions,
    stored: Option<&Stored>,
    recovering: bool,
) -> Result<()> {
    let place = entries.iter().position(is_mqb).ok_or_else(no_mqb)?;
    let mqb_name = name_of(&entries[place]).to_owned();
    let changed = |key: &str| AppError::conflict(format!("{key} changed in {cutscene} outside this editor"));
    if let Some(old) = stored {
        if mqb_name != old.mqb_name
            || entries.iter().filter(|entry| is_mqb(entry)).nth(1).is_some()
            || !recovering && old.mqb.as_ref() != entries[place].bytes.as_slice()
        {
            return Err(changed(&mqb_name));
        }
    }
    let start = file_start(&mqb_name);
    let separator = if mqb_name[..start].ends_with('/') { "/" } else { "\\" };
    let old = mqb_name[start..].split('.').next().unwrap_or_default();
    let renamed = |name: &str| {
        if old.eq_ignore_ascii_case(cutscene) {
            return name.to_owned();
        }
        let name = replace_folder(name, old, cutscene);
        let (folder, file) = name.split_at(file_start(&name));
        match file.split_once('.') {
            Some((stem, rest)) if stem.eq_ignore_ascii_case(old) => format!("{folder}{cutscene}.{rest}"),
            _ => name,
        }
    };

    let mut mqb_entry = entries.remove(place);
    let new_name = renamed(&mqb_name);
    let folder = new_name[..file_start(&new_name)].to_owned();
    mqb_entry.name = Some(new_name);
    mqb_entry.bytes = mqb;
    let mut flags = mqb_entry.flags;
    let mut rebuilt = vec![mqb_entry];
    let mut kept = HashMap::new();
    let mut found = HashSet::new();
    for mut entry in entries.drain(..) {
        if let Some(key) = key_of(&entry) {
            if let Some(old) = stored {
                let requested = havok.get(&key);
                let Some(previous) = old.havok.get(&key) else {
                    // An externally added clip is not a local deletion.
                    if requested.is_some() {
                        return Err(changed(&key));
                    }
                    rebuilt.push(entry);
                    continue;
                };
                if !found.insert(key.clone()) || old.paths.get(&key).map(String::as_str) != entry.name.as_deref() {
                    return Err(changed(&key));
                }
                if requested != Some(previous)
                    && (!recovering || requested.is_none())
                    && dcx::unwrap_dcx(&entry.bytes, options)?.0.as_ref() != &*previous.0
                {
                    return Err(changed(&key));
                }
            }
            flags = entry.flags;
            if !havok.contains_key(&key) || kept.contains_key(&key) {
                continue;
            }
            kept.insert(key, rebuilt.len());
        }
        entry.name = entry.name.map(|name| renamed(&name));
        rebuilt.push(entry);
    }

    if let Some(key) = stored.and_then(|old| old.havok.keys().find(|key| !found.contains(*key))) {
        return Err(changed(key));
    }

    let mut ids: HashSet<_> = rebuilt.iter().map(|entry| entry.id).collect();
    for (key, (bytes, compression)) in havok {
        if stored.is_some_and(|old| old.havok.get(key) == havok.get(key)) {
            // Leave the latest bytes in place, including their compression.
            continue;
        }
        let packed = || match compression {
            DcxType::None => Ok(bytes.to_vec()),
            compression => dcx::compress(bytes, *compression),
        };
        if let Some(&place) = kept.get(key) {
            let entry: &mut BinderFile = &mut rebuilt[place];
            let is_same = *dcx::unwrap_dcx(&entry.bytes, options)?.0 == **bytes;
            if !is_same {
                entry.bytes = packed()?;
            }
            continue;
        }
        let id = free_id(key, &ids);
        ids.insert(id);
        let name = format!("{folder}{}.hkx", key.replace('/', separator));
        rebuilt.push(BinderFile::new(flags, id, Some(name), packed()?));
    }
    rebuilt.sort_by_key(|entry| entry.id);
    *entries = rebuilt;
    Ok(())
}

/// The id that the games would give an entry: 900010 for `cut0090/a0010`. If that is taken it is the next free one.
fn free_id(key: &str, taken: &HashSet<i32>) -> i32 {
    const END: i32 = 100_000_000;
    let number = |text: &str, prefix: &str| -> Option<i32> {
        let digits = text.strip_prefix(prefix)?;
        digits.bytes().all(|byte| byte.is_ascii_digit()).then(|| digits.parse().ok()).flatten()
    };
    let of_key = || {
        let (cut, file) = key.split_once('/')?;
        let id = number(cut, "cut")?.checked_mul(10000)?.checked_add(number(file, "a")?)?;
        (id < END).then_some(id)
    };
    let highest = || taken.iter().copied().filter(|id| *id < END).max().unwrap_or(0);
    let mut id = of_key().unwrap_or_else(|| highest() + 1);
    while taken.contains(&id) {
        id += 1;
    }
    id
}
