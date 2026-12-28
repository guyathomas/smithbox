//! Entry file lists, part token binders and AI thread assignments.
use std::collections::BTreeMap;
use std::sync::Arc;

use sb_assets::Enfl;
use sb_containers::{binder::FileFlags, read_file_with, unwrap_dcx, BinderFile, Bnd4, DcxType, ReadOptions};
use sb_contract::{AppError, ProjectType, Result};
use sb_io::SoulsFile;
use sb_mapfiles::aith::{Aith, Entry};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{load::LoadList, ListKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Content {
    Load(LoadList),
    Entry { file: Enfl, sources: BTreeMap<String, Option<String>> },
    Tokens(Tokens),
    Threads(Threads),
}
impl Content {
    pub fn read(kind: ListKind, bytes: &[u8], options: &ReadOptions) -> Result<(Self, DcxType)> {
        Ok(match kind {
            ListKind::Load => {
                let (data, compression) = unwrap_dcx(bytes, options)?;
                (Self::Load(LoadList::read(&data)), compression)
            }
            ListKind::Entry => {
                let (file, compression) = read_file_with::<Enfl>(bytes, options)?;
                if file.struct2s.len() != file.strings.len() {
                    return Err(AppError::invalid("Missing entry file list values"));
                }
                (Self::Entry { file, sources: BTreeMap::new() }, compression)
            }
            ListKind::Tokens => {
                let (bnd, compression) = read_file_with::<Bnd4>(bytes, options)?;
                (Self::Tokens(Tokens::read(bnd)?), compression)
            }
            ListKind::Threads => {
                let (file, compression) = read_file_with::<Aith>(bytes, options)?;
                (Self::Threads(Threads::new(file)), compression)
            }
        })
    }
    pub fn write(&self) -> Result<Vec<u8>> {
        Ok(match self {
            Self::Load(file) => file.write(),
            Self::Entry { file, .. } => file.to_bytes()?,
            Self::Threads(t) => {
                if t.maps.iter().any(|map| !t.data.entries.iter().any(|e| e.map_name() == map.name)) {
                    return Err(AppError::invalid("Generate the thread assignments before saving a new map"));
                }
                t.data.to_bytes()?
            }
            Self::Tokens(file) => file.write()?.to_bytes()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Tokens {
    original: Arc<Bnd4>,
    pub lists: BTreeMap<String, Vec<i32>>,
}

fn list_name(name: Option<&str>) -> Result<&str> {
    let base = name.unwrap_or_default().rsplit(['\\', '/']).next().unwrap_or_default();
    let (id, ext) = base.rsplit_once('.').ok_or_else(|| AppError::invalid("Expected a PTIDL file"))?;
    if !ext.eq_ignore_ascii_case("ptidl") || id.is_empty() {
        return Err(AppError::invalid("Unrecognized PTIDL file"));
    }
    Ok(id)
}
impl Tokens {
    pub(super) fn read(bnd: Bnd4) -> Result<Self> {
        let mut lists = BTreeMap::new();
        for file in &bnd.files {
            let text = std::str::from_utf8(&file.bytes).map_err(|_| AppError::invalid("Invalid token list"))?;
            let values = text
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.parse::<i32>().map_err(|_| AppError::invalid(format!("Invalid token ID {s}"))))
                .collect::<Result<_>>()?;
            let id = list_name(file.name.as_deref())?;
            if lists.insert(id.to_owned(), values).is_some() {
                return Err(AppError::invalid("Two token files have the same map ID"));
            }
        }
        Ok(Self { original: Arc::new(bnd), lists })
    }
    pub(super) fn write(&self) -> Result<Bnd4> {
        let mut binder = (*self.original).clone();
        let template = binder.files.first();
        let folder = template
            .and_then(|file| file.name.as_deref())
            .map(|path| &path[..path.rfind(['\\', '/']).map_or(0, |i| i + 1)])
            .unwrap_or(r"W:\FNR\data\Target\INTERROOT_win64\map\PartsTokenIdList\List\")
            .to_string();
        let flags = template.map_or(FileFlags::FLAG1, |f| f.flags);
        let mut files = BTreeMap::new();
        for file in std::mem::take(&mut binder.files) {
            files.insert(list_name(file.name.as_deref())?.to_owned(), file);
        }
        for (id, (name, values)) in self.lists.iter().enumerate() {
            let mut file = files
                .remove(name)
                .unwrap_or_else(|| BinderFile::new(flags, 0, Some(format!("{folder}{name}.ptidl")), Vec::new()));
            file.id = id as i32;
            let mut text = String::new();
            for value in values {
                use std::fmt::Write;
                let _ = writeln!(text, "{value}");
            }
            file.bytes = text.into_bytes();
            binder.files.push(file)
        }
        Ok(binder)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, TS)]
pub(super) struct ThreadMap {
    pub name: String,
    pub block: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Threads {
    pub maps: Vec<ThreadMap>,
    pub data: Aith,
}

impl Threads {
    pub fn new(data: Aith) -> Self {
        let mut maps = Vec::new();
        for e in &data.entries {
            let name = e.map_name();
            if !maps.iter().any(|m: &ThreadMap| m.name == name) {
                maps.push(ThreadMap { name, block: e.block_index() })
            }
        }
        Self { maps, data }
    }

    /// The slot counters continue across the placement map. Only Enemy parts get a slot.
    pub fn generate(&mut self, count: impl Fn(&str) -> Result<usize>) -> Result<()> {
        let mut entries = Vec::new();
        for map in &self.maps {
            let [map_aa, map_bb, map_cc, map_dd] = map_id(&map.name)?;
            let n = count(&map.name)?;
            if n > 0x100000 {
                return Err(AppError::invalid("Too many enemies for an AITH selector"));
            }
            for index in 0..n {
                let mut entry = Entry { map_aa, map_bb, map_cc, map_dd, ..Default::default() };
                entry.set_index(index as u32);
                entry.set_block_index(map.block);
                entries.push(entry)
            }
        }
        self.data.entries = entries;
        self.assign();
        self.maps.retain(|m| self.data.entries.iter().any(|e| e.map_name() == m.name));
        Ok(())
    }
    pub fn assign(&mut self) {
        for (i, entry) in self.data.entries.iter_mut().enumerate() {
            entry.slot5 = (i % 5) as u8;
            entry.slot6 = (i % 6) as u8;
            entry.slot12 = (i % 12) as u8;
        }
    }
}

pub(super) fn map_id(name: &str) -> Result<[u8; 4]> {
    let err = || AppError::invalid("Expected a map ID such as m01_03_70_00");
    let mut parts = name.strip_prefix('m').ok_or_else(err)?.split('_');
    let mut id = [0; 4];
    for part in &mut id {
        let value = parts.next().ok_or_else(err)?;
        if value.len() != 2 || !value.bytes().all(|i| i.is_ascii_digit()) {
            return Err(err());
        }
        *part = value.parse().map_err(|_| err())?;
    }
    if parts.next().is_some() {
        return Err(err());
    }
    Ok(id)
}

pub(super) fn owner(game: ProjectType, name: &str) -> Option<String> {
    use ProjectType::*;
    let id = name.get(1..)?.split('_').next()?.parse::<u64>().ok()?;
    if id < 1_000_000 {
        return None;
    }
    if matches!(game, DS3 | BB | SDT) {
        return Some(format!("m{:02}_{:02}_00_00", id / 100_000, id / 10_000 % 10));
    }
    if id >= 1_000_000_000 {
        let area = match (game, id / 100_000_000) {
            (ER | NR, 10) => 60,
            (ER | NR, 20) => 61,
            (_, n) => n,
        };
        return Some(format!("m{area:02}_{:02}_{:02}_00", id / 1_000_000 % 100, id / 10_000 % 100));
    }
    Some(format!("m{:02}_{:02}_00_00", id / 1_000_000, id / 10_000 % 100))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thread_assignments_follow_map_order_and_keep_selector_fields() {
        let mut threads = Threads::new(Aith::default());
        threads.maps = vec![
            ThreadMap { name: "m01_02_03_04".into(), block: 18 },
            ThreadMap { name: "m00_10_00_00".into(), block: 254 },
        ];
        threads.generate(|name| Ok(if name.starts_with("m01") { 13 } else { 2 })).unwrap();
        let bytes = threads.data.to_bytes().unwrap();
        assert_eq!(&bytes[13 * 16..14 * 16], &[0, 0, 224, 31, 0, 0, 10, 0, 3, 1, 1, 0, 0, 0, 0, 100]);
        assert_eq!(threads.data.entries[14].index(), 1);
        assert_eq!(threads.data.entries[13].block_index(), 254);
        assert_eq!(threads.data.entries[14].map_name(), "m00_10_00_00");
        assert_eq!(Threads::new(Aith::from_bytes(&bytes).unwrap()), threads);
        assert!(map_id("m0_01_03_04").is_err());
    }
    #[test]
    fn token_lists_rebuild_in_ordinal_order_and_inherit_file_flags() {
        let mut bnd = Bnd4::default();
        bnd.files.push(BinderFile::new(
            FileFlags::FLAG1,
            5,
            Some(r"X:\lists\m20_00_00_00.ptidl".to_owned()),
            b"12\n-3\n".to_vec(),
        ));
        let mut tokens = Tokens::read(bnd).unwrap();
        tokens.lists.insert("m10_00_00_00".to_owned(), vec![3, 1, 1]);
        let out = tokens.write().unwrap();
        assert_eq!(out.files[0].bytes, b"3\n1\n1\n");
        assert_eq!(out.files[0].name.as_deref(), Some(r"X:\lists\m10_00_00_00.ptidl"));
        assert_eq!(out.files[1].id, 1);
        assert_eq!(out.files[1].bytes, b"12\n-3\n");
        assert_eq!(Tokens::read(Bnd4::from_bytes(&out.to_bytes().unwrap()).unwrap()).unwrap().lists, tokens.lists)
    }
    #[test]
    fn owner_ids_follow_game_specific_numbering() {
        use ProjectType::*;
        assert_eq!(owner(ER, "e1044500010_1").as_deref(), Some("m60_44_50_00"));
        assert_eq!(owner(DS3, "i3010000").as_deref(), Some("m30_01_00_00"));
        assert_eq!(owner(BB, "i12"), None);
        assert_eq!(owner(AC6, "e10010000").as_deref(), Some("m10_01_00_00"))
    }
}
