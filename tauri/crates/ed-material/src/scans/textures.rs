//! Every texture name of the project and the game, and the containers that have it (`MaterialTextureIndex.cs`). Only the
//! tables of TPFs are read, and of packed textures only the header, whose file names are the names of the textures.

use std::collections::HashSet;
use std::fmt::Write;
use std::ops::ControlFlow;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use indexmap::IndexMap;
use parking_lot::Mutex;
use sb_contract::{AppError, Part, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_project::project_model::{FileEntry, FileKind};
use sb_project::vfs::{ProjectFiles, Text};
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::cache::{quoted, read_cache, scan_files, write_cache};
use super::tpf_names::{packed_files, texture_names, TPFS};
use crate::bank::text_of;
use crate::containers::Containers;
use crate::material::{find_name, name_key, short_name};
use sb_project::kept_scan::{has_newer, now, read_time, time_text};

const FILE: &str = "Textures.json";
/// What the names of files with textures have in them, to tell that a scan is out of date.
const TEXTURE_FILES: [&str; 7] = [".tpf", "texbnd", "partsbnd", "objbnd", "chrbnd", "commonbnd", "ffxbnd"];

/// What the last scan found, which can be long ago. Nothing before the first one.
#[derive(Debug, Default)]
pub struct TextureIndex {
    scan: Option<Scan>,
    /// Held by the scan that runs.
    running: Arc<Mutex<()>>,
}

impl Part for TextureIndex {}

#[derive(Debug)]
struct Scan {
    at: DateTime<Utc>,
    is_stale: bool,
    /// Their paths.
    containers: Vec<String>,
    /// By their keys, sorted by those.
    names: IndexMap<Vec<u16>, Named>,
}

/// A texture name, and the containers that have it by their index.
#[derive(Debug)]
struct Named {
    name: String,
    containers: Vec<usize>,
}

/// The file in the project's folder.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Cache {
    #[serde(deserialize_with = "read_time")]
    scanned_at: DateTime<Utc>,
    #[serde(default)]
    containers: Vec<String>,
    #[serde(default)]
    names: IndexMap<String, Vec<usize>>,
}

/// How old the scan is and what it found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TextureIndexState {
    /// In UTC, as in ISO 8601. Null before the first scan.
    pub scanned_at: Option<String>,
    /// A file with textures in the project's folder was written since.
    pub is_stale: bool,
    pub names: usize,
}

/// A part of the texture names that have a text in them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct TextureNames {
    /// How many there are in all.
    pub total: usize,
    pub names: Vec<FoundTexture>,
}

/// Where a texture is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct FoundTexture {
    pub name: String,
    /// The paths of the containers that have it. None when there is no such texture, or no scan yet.
    pub containers: Vec<String>,
}

/// The name of the texture that a path or file name means: `N:\…\tex\AEG007_001_a.tif` and `AEG007_001_a.tpf.dcx` are
/// `AEG007_001_a`.
pub fn texture_name(path: &str) -> &str {
    let name = short_name(path);
    let split = name.len().checked_sub(4).filter(|at| name.is_char_boundary(*at));
    match split.map(|at| name.split_at(at)) {
        Some((name, extension)) if extension.eq_ignore_ascii_case(".tpf") => name,
        _ => name,
    }
}

impl TextureIndex {
    /// What a scan before kept.
    pub(crate) fn load(model: &ProjectModel, text: &Text) -> Self {
        let read = || -> Result<_> {
            let Some(cache) = read_cache::<Cache>(&model.files, FILE)? else { return Ok(None) };
            let is_stale = is_stale(&model.files, cache.scanned_at);
            Ok(Some(Scan::kept(cache, is_stale)))
        };
        let scan = read().unwrap_or_else(|error| {
            tracing::error!("{}: {error}", text("MAT_TextureIndex_Failed_Load", &[FILE]));
            None
        });
        Self { scan, running: Arc::default() }
    }

    pub fn has_scan(&self) -> bool {
        self.scan.is_some()
    }

    pub fn state(&self) -> TextureIndexState {
        let scan = self.scan.as_ref();
        TextureIndexState {
            scanned_at: scan.map(|scan| time_text(scan.at)),
            is_stale: scan.is_some_and(|scan| scan.is_stale),
            names: scan.map_or(0, |scan| scan.names.len()),
        }
    }

    /// The paths of the containers that have a texture of this name.
    pub fn containers(&self, name: &str) -> impl Iterator<Item = &str> {
        let found = self.scan.as_ref().and_then(|scan| Some((scan, scan.names.get(&name_key(name))?)));
        found.into_iter().flat_map(|(scan, named)| scan.of(named))
    }

    /// The places of the names with a text in them, for [`name`](Self::name).
    pub fn find(&self, text: &str) -> Vec<u32> {
        let text = text.trim();
        let names = (0..).zip(self.scan.iter().flat_map(|scan| scan.names.values()));
        let found = names.filter(|(_, named)| text.is_empty() || find_name(&named.name, text).is_some());
        found.map(|(place, _)| place).collect()
    }

    pub fn name(&self, place: u32) -> Option<&str> {
        Some(&self.scan.as_ref()?.names.get_index(place as usize)?.1.name)
    }

    /// The names with a text in them, whatever its case. A blank one is in all of them.
    pub fn search(&self, text: &str, start: usize, count: usize) -> TextureNames {
        let text = text.trim();
        let names = self.scan.iter().flat_map(|scan| scan.names.values().map(move |named| (scan, named)));
        let mut found = TextureNames { total: 0, names: Vec::new() };
        for (scan, named) in names.filter(|(_, named)| text.is_empty() || find_name(&named.name, text).is_some()) {
            if found.total >= start && found.names.len() < count {
                let containers = scan.of(named).map(str::to_owned).collect();
                found.names.push(FoundTexture { name: named.name.clone(), containers });
            }
            found.total += 1;
        }
        found
    }
}

impl Scan {
    fn kept(cache: Cache, is_stale: bool) -> Self {
        let mut names = IndexMap::new();
        for (name, mut containers) in cache.names {
            containers.retain(|index| *index < cache.containers.len());
            names.insert(name_key(&name), Named { name, containers });
        }
        names.sort_unstable_keys();
        Self { at: cache.scanned_at, is_stale, containers: cache.containers, names }
    }

    fn of<'a>(&'a self, named: &'a Named) -> impl Iterator<Item = &'a str> {
        named.containers.iter().map(|index| self.containers[*index].as_str())
    }

    /// As `JsonSerializer` writes it. The names are sorted, which they aren't in C#, where the order is by chance.
    fn to_json(&self) -> Result<String> {
        let mut text = format!("{{\"ScannedAt\":\"{}\",\"Containers\":[", time_text(self.at));
        let mut before = "";
        for path in &self.containers {
            let _ = write!(text, "{before}{}", quoted(path)?);
            before = ",";
        }
        text.push_str("],\"Names\":{");
        before = "";
        for Named { name, containers } in self.names.values() {
            let containers: Vec<_> = containers.iter().map(usize::to_string).collect();
            let _ = write!(text, "{before}{}:[{}]", quoted(name)?, containers.join(","));
            before = ",";
        }
        text.push_str("}}");
        Ok(text)
    }
}

/// Folders whose names begin with a dot are the program's own.
fn is_stale(files: &ProjectFiles, since: DateTime<Utc>) -> bool {
    let has_textures = |path: &str| TEXTURE_FILES.iter().any(|name| path.contains(name));
    let folders = std::fs::read_dir(files.root()).into_iter().flatten().flatten();
    folders
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .any(|entry| has_newer(&entry.path(), since, has_textures))
}

/// Reads the names of every texture of the project and the game and keeps them in the project's folder. A container that
/// can't be read is in the log.
pub(super) fn scan(cx: &TaskContext) -> Result<TextureIndexState> {
    let (model, settings, text, running) = cx.read(|project| {
        let model = project.parts.get::<ProjectModel>()?.clone();
        let running = project.parts.get::<TextureIndex>()?.running.clone();
        let shared = &project.shared;
        Ok((model, shared.get::<Settings>(), text_of(shared.get::<Localization>()), running))
    })?;
    let _running = running.try_lock().ok_or_else(|| AppError::conflict("The textures are being scanned already"))?;
    cx.title(text("MAT_Texture_Scan", &[]));
    let containers = Containers::new(model.descriptor.project_type, &settings)?;

    let list = |kind, is_packed| model.locator.list(kind).iter().map(move |entry| (entry, is_packed));
    let mut sources: Vec<(&FileEntry, bool)> = list(FileKind::Textures, false).collect();
    sources.extend(list(FileKind::PackedTextures, true));
    if containers.are_old() {
        // These games have the textures of characters in the binders of the characters
        sources.extend(list(FileKind::Characters, false));
    }
    let mut paths = HashSet::new();
    sources.retain(|(entry, _)| paths.insert(entry.path.key()));

    let found = scan_files(cx, sources.len(), |index| {
        let (entry, is_packed) = sources[index];
        let mut found = Vec::new();
        let read = (|| -> Result<()> {
            let Some(data) = model.files.fs().try_read(&entry.path)? else { return Ok(()) };
            if is_packed {
                let files = packed_files(&data, &containers).unwrap_or_default();
                found.extend(files.into_iter().filter_map(|file| file.name));
                return Ok(());
            }
            let mut add = |_: &str, data: &[u8]| {
                found.extend(texture_names(data).unwrap_or_default());
                ControlFlow::Continue(())
            };
            containers.each_file(&data, &TPFS, &mut add).map(|_| ())
        })();
        if let Err(error) = read {
            tracing::error!("{}: {error}", text("MAT_TextureIndex_Failed_Source", &[entry.path.as_str()]));
        }
        found
    })?;

    let mut names = IndexMap::<Vec<u16>, Named>::new();
    for (index, found) in found.iter().enumerate() {
        for name in found.iter().map(|name| texture_name(name)) {
            let named =
                names.entry(name_key(name)).or_insert_with(|| Named { name: name.to_owned(), containers: Vec::new() });
            if named.containers.last() != Some(&index) {
                named.containers.push(index);
            }
        }
    }
    names.sort_unstable_keys();
    let containers = sources.iter().map(|(entry, _)| entry.path.as_str().to_owned()).collect();
    let scan = Scan { at: now(), is_stale: false, containers, names };
    let json = scan.to_json()?;
    let state = super::finish(cx, |project| {
        let index = project.parts.get_mut::<TextureIndex>()?;
        index.scan = Some(scan);
        Ok(index.state())
    })?;
    if let Err(error) = write_cache(&model.files, FILE, &json) {
        tracing::error!("{}: {error}", text("MAT_TextureIndex_Failed_Save", &[FILE]));
    }
    let counts = [state.names, sources.len()].map(|count| count.to_string());
    tracing::info!("{}", text("MAT_TextureIndex_Scanned", &[&counts[0], &counts[1]]));
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::{texture_name, Scan};

    #[test]
    fn a_path_means_a_texture_by_its_name() {
        assert_eq!(texture_name(r"N:\GR\data\tex\AEG007_001_a.tif"), "AEG007_001_a");
        assert_eq!(texture_name("AEG007_001_a.TPF.dcx"), "AEG007_001_a");
        assert_eq!(texture_name("a.b.tpf"), "a.b");
        assert_eq!(texture_name("日本"), "日本");
        assert_eq!(texture_name(""), "");
    }

    #[test]
    fn a_kept_scan_is_the_file_of_csharp() {
        let text = include_str!("../../tests/fixtures/core/Textures.json");
        let scan = Scan::kept(serde_json::from_str(text).unwrap(), false);
        assert_eq!(scan.to_json().unwrap(), text);
        let broken = r#"{"ScannedAt":"2026-01-02T03:04:05Z","Containers":["a"],"Names":{"b":[0,1]}}"#;
        let scan = Scan::kept(serde_json::from_str(broken).unwrap(), false);
        assert_eq!(scan.of(scan.names.values().next().unwrap()).collect::<Vec<_>>(), ["a"]);
    }
}
