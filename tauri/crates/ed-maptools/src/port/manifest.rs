//! Persistent allocations shared with the C# port. A key is independent of the order in
//! which maps are ported. Original manifests stored the AET container without its group.
use sb_containers::BinderFile;
use sb_contract::{AppError, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "PascalCase")]
pub struct Manifest {
    pub aet_group: i32,
    pub aeg_group: i32,
    pub aet_ids: BTreeMap<String, i32>,
    pub matbins: BTreeMap<String, String>,
    pub models: BTreeMap<String, String>,
    pub cleared: BTreeMap<String, Vec<String>>,
    /// Per target. Older C# manifests carry allocations but no ownership evidence.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub placement_digests: BTreeMap<String, String>,
    /// Last published contents of each generated map model or asset container.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub file_digests: BTreeMap<String, String>,
    /// Contents written by this port inside shared MATBIN, collision and texture archives.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub member_digests: BTreeMap<String, String>,
    /// Generated asset row revisions, including the last saved one while edits are pending.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub row_digests: BTreeMap<i32, BTreeSet<String>>,
}
impl Default for Manifest {
    fn default() -> Self {
        Self {
            aet_group: -1,
            aeg_group: -1,
            aet_ids: BTreeMap::new(),
            matbins: BTreeMap::new(),
            models: BTreeMap::new(),
            cleared: BTreeMap::new(),
            placement_digests: BTreeMap::new(),
            file_digests: BTreeMap::new(),
            member_digests: BTreeMap::new(),
            row_digests: BTreeMap::new(),
        }
    }
}

fn folded<T>(map: BTreeMap<String, T>) -> Result<BTreeMap<String, T>> {
    let mut lower = BTreeMap::new();
    for (key, value) in map {
        if lower.insert(key.to_lowercase(), value).is_some() {
            return Err(AppError::invalid(format!("Duplicate allocation for {key} in the map port manifest.")));
        }
    }
    Ok(lower)
}

fn valid_leaf(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\\', ':', '\0'])
}

impl Manifest {
    pub fn read(data: &[u8]) -> Result<Self> {
        let mut result: Self = serde_json::from_slice(data.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(data))
            .map_err(|e| AppError::invalid(format!("Invalid map port manifest: {e}")))?;
        result.aet_ids = folded(result.aet_ids)?;
        result.models = folded(result.models)?;
        result.cleared = folded(result.cleared)?;
        result.placement_digests = folded(result.placement_digests)?;
        result.file_digests = folded(result.file_digests)?;
        result.member_digests = folded(result.member_digests)?;
        if !(-1..1000).contains(&result.aet_group)
            || !(-1..1000).contains(&result.aeg_group)
            || result.aet_ids.values().any(|v| !(0..1_000_000).contains(v))
            || result.matbins.values().chain(result.models.values()).any(|s| !valid_leaf(s))
        {
            return Err(AppError::invalid("The port manifest contains an invalid name or group number."));
        }
        if result.aet_group >= 0 {
            for value in result.aet_ids.values_mut().filter(|v| **v < 1000) {
                *value += result.aet_group * 1000;
            }
        }
        Ok(result)
    }

    /// Allocations in older manifests only identify a name. An existing member
    /// can be adopted if it is identical, or replaced if we last wrote it.
    pub(super) fn member(&mut self, archive: &str, name: &str, current: Option<String>, next: String) -> Result<()> {
        let key = format!("{archive}|{name}").to_lowercase();
        if current.as_ref().is_some_and(|old| *old != next && self.member_digests.get(&key) != Some(old)) {
            return Err(AppError::conflict(format!(
                "Cannot verify {name} in {archive} against the last port. Back up your changes and move this entry before replacing it."
            )));
        }
        self.member_digests.insert(key, next);
        Ok(())
    }

    pub(super) fn binder_member(
        &mut self,
        archive: &str,
        name: &str,
        current: Option<&BinderFile>,
        next: &[u8],
    ) -> Result<()> {
        if current.is_some_and(|file| !file.name.as_deref().is_some_and(|old| old.eq_ignore_ascii_case(name))) {
            return Err(AppError::conflict(format!("{name} exists in another folder of {archive}.")));
        }
        let digest = |bytes: &[u8]| super::game::hex_digest(&Sha256::digest(bytes));
        self.member(archive, name, current.map(|file| digest(&file.bytes)), digest(next))
    }

    pub fn model_number(
        &mut self,
        target: &str,
        source: &str,
        model: &str,
        exists: impl Fn(&str) -> bool,
    ) -> Result<String> {
        let key = format!("{target}|{source}|{model}").to_ascii_lowercase();
        let prefix = format!("{target}|").to_ascii_lowercase();
        let kind = model.chars().next().ok_or_else(|| AppError::invalid("Missing source model."))?.to_ascii_lowercase();
        let valid = |s: &str| s.len() == 6 && s.bytes().all(|b| b.is_ascii_digit());
        if let Some(number) = self.models.get(&key) {
            return valid(number)
                .then(|| number.clone())
                .ok_or_else(|| AppError::invalid(format!("Invalid model number in manifest: {number}")));
        }
        let used: BTreeSet<&String> = self
            .models
            .iter()
            .filter(|(name, _)| {
                name.starts_with(&prefix) && name.rsplit('|').next().is_some_and(|s| s.starts_with(kind))
            })
            .map(|(_, v)| v)
            .collect();
        let mut number = model[kind.len_utf8()..].to_string();
        if !valid(&number) || used.contains(&number) || exists(&number) {
            number = (900_000..1_000_000)
                .map(|n| n.to_string())
                .find(|n| !used.contains(n) && !exists(n))
                .ok_or_else(|| AppError::refused(format!("No more free {kind} models for {target}.")))?;
        }
        self.models.insert(key, number.clone());
        Ok(number)
    }

    pub fn record(&mut self, target: &str, category: &str, removed: impl IntoIterator<Item = String>) {
        let names = self.cleared.entry(format!("{target}|{category}").to_ascii_lowercase()).or_default();
        for name in removed {
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
    }

    pub fn start_aet(&mut self, groups: &Groups) -> Result<i32> {
        if self.aet_group < 0 {
            self.aet_group = groups.free(self.aet_ids.values().map(|id| id / 1000))?;
        }
        Ok(self.aet_group)
    }

    pub fn container(&mut self, groups: &Groups, key: &str) -> Result<i32> {
        let key = key.to_lowercase();
        let id = if let Some(id) = self.aet_ids.get(&key) {
            *id
        } else {
            self.start_aet(groups)?;
            let id = groups.allocate(&mut self.aet_group, self.aet_ids.values().copied())?;
            self.aet_ids.insert(key, id);
            id
        };
        Ok(id)
    }

    pub fn texture(&mut self, groups: &Groups, key: &str, suffix: &str) -> Result<String> {
        let id = self.container(groups, key)?;
        Ok(format!("AET{:03}_{:03}_{suffix}", id / 1000, id % 1000))
    }

    pub fn start_aeg(&mut self, groups: &Groups, prefix: &str) -> Result<i32> {
        if self.aeg_group < 0 {
            let mine = self.assets(prefix)?;
            self.aeg_group = if prefix == "asset|" && !mine.is_empty() {
                mine.iter().max().unwrap() / 1000
            } else {
                groups.free(mine.into_iter().map(|id| id / 1000))?
            };
        }
        Ok(self.aeg_group)
    }

    fn assets(&self, prefix: &str) -> Result<Vec<i32>> {
        self.models
            .iter()
            .filter(|(key, _)| key.starts_with(prefix))
            .map(|(_, name)| {
                asset_id(name).ok_or_else(|| AppError::invalid(format!("Invalid asset name in manifest: {name}")))
            })
            .collect()
    }

    pub fn asset(&mut self, groups: &Groups, prefix: &str, model: &str) -> Result<String> {
        let key = format!("{prefix}{model}").to_ascii_lowercase();
        if let Some(name) = self.models.get(&key) {
            asset_id(name).ok_or_else(|| AppError::invalid(format!("Invalid asset name in manifest: {name}")))?;
            return Ok(name.clone());
        }
        self.start_aeg(groups, prefix)?;
        let mine = self.assets(prefix)?;
        let id = groups.allocate(&mut self.aeg_group, mine.into_iter())?;
        let name = format!("AEG{:03}_{:03}", id / 1000, id % 1000);
        self.models.insert(key, name.clone());
        Ok(name)
    }
}

pub fn asset_id(name: &str) -> Option<i32> {
    if !name.is_ascii() || name.len() != 10 || !name[..3].eq_ignore_ascii_case("aeg") || !name[6..].starts_with('_') {
        return None;
    }
    let digits = format!("{}{}", &name[3..6], &name[7..]);
    digits.bytes().all(|c| c.is_ascii_digit()).then(|| digits.parse().ok()).flatten()
}

pub struct Groups {
    pub first: i32,
    pub used: BTreeSet<i32>,
    // A manifest keeps its group across runs. A new model or texture in
    // that group can belong to the user, even if the port has never seen it.
    occupied: BTreeSet<i32>,
}
impl Groups {
    pub fn new<'a>(first: i32, prefix: &str, paths: impl IntoIterator<Item = &'a String>) -> Self {
        fn number(text: &str) -> Option<i32> {
            if text.len() != 3 || !text.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            text.parse().ok()
        }
        let mut result = Self { first, used: BTreeSet::new(), occupied: BTreeSet::new() };
        let stem = prefix.rsplit('/').next().unwrap_or_default();
        for path in paths {
            let Some((group, file)) = path.strip_prefix(prefix).and_then(|s| s.split_once('/')) else { continue };
            let Some(g) = number(group) else { continue };
            result.used.insert(g);
            // All the AEG collision layers and both AET resolutions share an ID.
            let Some(suffix) =
                file.strip_prefix(stem).and_then(|s| s.strip_prefix(group)).and_then(|s| s.strip_prefix('_'))
            else {
                continue;
            };
            if let Some(n) = suffix.split(['_', '.']).next().and_then(number) {
                result.occupied.insert(g * 1000 + n);
            }
        }
        result
    }
    pub(super) fn reserve_rows(&mut self, ids: &BTreeSet<i32>) {
        for &id in ids.range(0..1_000_000) {
            self.used.insert(id / 1000);
            self.occupied.insert(id);
        }
    }
    fn free(&self, mine: impl Iterator<Item = i32>) -> Result<i32> {
        let mine: BTreeSet<i32> = mine.collect();
        let first = self.first.clamp(1, 999);
        (first..1000)
            .chain(1..first)
            .find(|g| !self.used.contains(g) && !mine.contains(g))
            .ok_or_else(|| AppError::refused("There is no free group for the port."))
    }
    fn allocate(&self, group: &mut i32, ids: impl Iterator<Item = i32>) -> Result<i32> {
        let mut taken = [false; 1000];
        let start = *group * 1000;
        for &id in self.occupied.range(start..start + 1000) {
            taken[(id - start) as usize] = true;
        }
        let mut mine = BTreeSet::new();
        for id in ids {
            mine.insert(id / 1000);
            if id / 1000 == *group {
                taken[(id % 1000) as usize] = true
            }
        }
        if let Some(number) = taken.iter().position(|b| !*b) {
            Ok(*group * 1000 + number as i32)
        } else {
            *group = self.free(mine.into_iter())?;
            Ok(*group * 1000)
        }
    }
}

#[test]
fn resumed_groups_reserve_project_files_and_loaded_rows_without_moving_previous_allocations() {
    let paths = [
        "/asset/aeg/aeg800/aeg800_000.geombnd.dcx".into(),
        "/asset/aeg/aeg800/aeg800_001_l.geomhkxbnd.dcx".into(),
        "/asset/aeg/aeg800/aeg800_002_h.geomhkxbnd.dcx".into(),
        "/asset/aet/aet900/aet900_000_l.tpf.dcx".into(),
        "/asset/aet/aet900/aet900_001.tpf.dcx".into(),
    ];
    let mut assets = Groups::new(800, "/asset/aeg/aeg", &paths);
    assets.reserve_rows(&BTreeSet::from([800_003, 800_004]));
    let textures = Groups::new(900, "/asset/aet/aet", &paths);
    let mut manifest = Manifest { aeg_group: 800, aet_group: 900, ..Default::default() };
    manifest.models.insert("asset|o1000".into(), "AEG800_000".into());
    manifest.aet_ids.insert("old".into(), 900_001);
    assert_eq!(manifest.asset(&assets, "asset|", "o1000").unwrap(), "AEG800_000");
    assert_eq!(manifest.asset(&assets, "asset|", "o1001").unwrap(), "AEG800_005");
    assert_eq!(manifest.texture(&textures, "old", "n").unwrap(), "AET900_001_n");
    assert_eq!(manifest.texture(&textures, "new", "a").unwrap(), "AET900_002_a");

    assets.reserve_rows(&(800_006..802_000).collect());
    assert_eq!(manifest.asset(&assets, "asset|", "o1002").unwrap(), "AEG802_000");
}
