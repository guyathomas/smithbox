//! Which models use each material (`MaterialUsage.cs`). Models are read as they are saved.

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use std::ops::ControlFlow;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use indexmap::IndexMap;
use parking_lot::Mutex;
use sb_contract::{AppError, Part, Result, TaskContext};
use sb_project::project_model::names::culture_order;
use sb_project::project_model::{FileKind, ProjectModel};
use sb_project::vfs::{ProjectFiles, Text};
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::cache::{quoted, read_cache, scan_files, write_cache};
use super::flver_names::{material_paths, FLVERS};
use crate::bank::text_of;
use crate::containers::Containers;
use crate::material::{name_key, short_name};
use sb_project::kept_scan::{has_newer, now, read_time, time_text};

const FILE: &str = "Usage.json";
/// What the project's folder is looked through for, to tell that a scan is out of date.
const FOLDERS: [&str; 6] = ["chr", "asset", "obj", "parts", "map", "model"];
const SOURCES: [(FileKind, &str); 4] = [
    (FileKind::Characters, "Character"),
    (FileKind::Assets, "Asset"),
    (FileKind::Parts, "Part"),
    (FileKind::MapPieces, "MapPiece"),
];

/// A model that uses a material.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all(serialize = "camelCase", deserialize = "PascalCase"))]
pub struct MaterialUse {
    /// The path of the container that the model is in.
    pub container: String,
    pub container_name: String,
    /// `Character`, `Asset`, `Part` or `MapPiece`.
    pub kind: String,
    /// The file in the container.
    pub flver: String,
}

/// The materials of a model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ModelMaterials {
    pub kind: String,
    /// Their short names.
    pub materials: Vec<String>,
}

/// What the last scan found, which can be long ago. Nothing before the first one.
#[derive(Debug, Default)]
pub struct MaterialUsage {
    scan: Option<Scan>,
    /// Held by the scan that runs.
    running: Arc<Mutex<()>>,
}

impl Part for MaterialUsage {}

#[derive(Debug)]
struct Scan {
    at: DateTime<Utc>,
    is_stale: bool,
    containers: usize,
    flvers: usize,
    /// By the key of the material's short name, sorted by it.
    uses: BTreeMap<Vec<u16>, Material>,
    models: HashMap<Vec<u16>, ModelMaterials>,
}

#[derive(Debug)]
struct Material {
    name: String,
    uses: Vec<Arc<MaterialUse>>,
}

/// The file in the project's folder.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Cache {
    #[serde(deserialize_with = "read_time")]
    scanned_at: DateTime<Utc>,
    #[serde(default)]
    containers: usize,
    #[serde(default)]
    flvers: usize,
    #[serde(default)]
    uses: IndexMap<String, Vec<MaterialUse>>,
}

/// How old the scan is and what it went through.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UsageState {
    /// In UTC, as in ISO 8601. Null before the first scan.
    pub scanned_at: Option<String>,
    /// A model in the project's folder was written since.
    pub is_stale: bool,
    pub containers: usize,
    pub flvers: usize,
}

impl MaterialUsage {
    /// What a scan before kept.
    pub(crate) fn load(model: &ProjectModel, text: &Text) -> Self {
        let read = || -> Result<_> {
            let Some(cache) = read_cache::<Cache>(&model.files, FILE)? else { return Ok(None) };
            let is_stale = is_stale(&model.files, cache.scanned_at);
            Ok(Some(Scan::kept(cache, is_stale)))
        };
        let scan = read().unwrap_or_else(|error| {
            tracing::error!("{}: {error}", text("MAT_Usage_Failed_Load", &[FILE]));
            None
        });
        Self { scan, running: Arc::default() }
    }

    pub fn has_scan(&self) -> bool {
        self.scan.is_some()
    }

    pub fn state(&self) -> UsageState {
        let scan = self.scan.as_ref();
        UsageState {
            scanned_at: scan.map(|scan| time_text(scan.at)),
            is_stale: scan.is_some_and(|scan| scan.is_stale),
            containers: scan.map_or(0, |scan| scan.containers),
            flvers: scan.map_or(0, |scan| scan.flvers),
        }
    }

    /// The models that use the material with this short name.
    pub fn uses(&self, name: &str) -> &[Arc<MaterialUse>] {
        let material = self.scan.as_ref().and_then(|scan| scan.uses.get(&name_key(name)));
        material.map_or(&[], |material| &material.uses)
    }

    /// The materials of a model, by the name the game has for it, such as `c2010` or `AEG099_001`.
    pub fn model(&self, name: &str) -> Option<&ModelMaterials> {
        self.scan.as_ref()?.models.get(&name_key(name))
    }
}

impl Scan {
    fn new(
        at: DateTime<Utc>,
        is_stale: bool,
        (containers, flvers): (usize, usize),
        uses: BTreeMap<Vec<u16>, Material>,
    ) -> Self {
        let mut models = HashMap::<_, ModelMaterials>::new();
        // The materials come in the order that they have in a model's list
        for material in uses.values() {
            for of in &material.uses {
                let model = models
                    .entry(name_key(model_name(&of.flver)))
                    .or_insert_with(|| ModelMaterials { kind: of.kind.clone(), materials: Vec::new() });
                if model.materials.last() != Some(&material.name) {
                    model.materials.push(material.name.clone());
                }
            }
        }
        Self { at, is_stale, containers, flvers, uses, models }
    }

    fn kept(cache: Cache, is_stale: bool) -> Self {
        let mut shared = HashSet::<Arc<MaterialUse>>::new();
        let mut share = |of: MaterialUse| {
            let of = Arc::new(of);
            shared.get(&of).cloned().unwrap_or_else(|| {
                shared.insert(of.clone());
                of
            })
        };
        let mut uses = BTreeMap::new();
        for (name, of) in cache.uses {
            let of = of.into_iter().map(&mut share).collect();
            uses.insert(name_key(&name), Material { name, uses: of });
        }
        Self::new(cache.scanned_at, is_stale, (cache.containers, cache.flvers), uses)
    }

    /// As `JsonSerializer` writes it. The names are sorted, which they aren't in C#, where the order is by chance.
    fn to_json(&self) -> Result<String> {
        let mut models = HashMap::<*const MaterialUse, String>::new();
        let mut text = format!(
            "{{\"ScannedAt\":\"{}\",\"Containers\":{},\"Flvers\":{},\"Uses\":{{",
            time_text(self.at),
            self.containers,
            self.flvers
        );
        let mut before = "";
        for material in self.uses.values() {
            let _ = write!(text, "{before}{}:[", quoted(&material.name)?);
            before = "";
            for of in &material.uses {
                let json = match models.entry(Arc::as_ptr(of)) {
                    Entry::Occupied(known) => known.into_mut(),
                    Entry::Vacant(new) => new.insert(format!(
                        "{{\"Container\":{},\"ContainerName\":{},\"Kind\":{},\"Flver\":{}}}",
                        quoted(&of.container)?,
                        quoted(&of.container_name)?,
                        quoted(&of.kind)?,
                        quoted(&of.flver)?
                    )),
                };
                text.push_str(before);
                text.push_str(json);
                before = ",";
            }
            text.push(']');
            before = ",";
        }
        text.push_str("}}");
        Ok(text)
    }
}

/// The file name up to its first dot.
fn model_name(flver: &str) -> &str {
    let name = flver.rsplit(['\\', '/']).next().unwrap_or(flver);
    name.split('.').next().unwrap_or(name)
}

fn is_stale(files: &ProjectFiles, since: DateTime<Utc>) -> bool {
    let is_model = |path: &str| path.contains("bnd") || path.contains(".flver");
    FOLDERS.iter().any(|folder| has_newer(&files.root().join(folder), since, is_model))
}

/// Reads the materials of every model of the project and the game, without the meshes, and keeps what it found in the
/// project's folder. A model that can't be read is in the log.
pub(super) fn scan(cx: &TaskContext) -> Result<UsageState> {
    let (model, settings, text, running) = cx.read(|project| {
        let model = project.parts.get::<ProjectModel>()?.clone();
        let running = project.parts.get::<MaterialUsage>()?.running.clone();
        let shared = &project.shared;
        Ok((model, shared.get::<Settings>(), text_of(shared.get::<Localization>()), running))
    })?;
    let _running = running.try_lock().ok_or_else(|| AppError::conflict("The models are being scanned already"))?;
    cx.title(text("MAT_UsedBy_Scan", &[]));
    let containers = Containers::new(model.descriptor.project_type, &settings)?;

    let sources: Vec<_> = SOURCES
        .iter()
        .flat_map(|(kind, name)| model.locator.list(*kind).iter().map(move |entry| (entry, *name)))
        .collect();
    let found = scan_files(cx, sources.len(), |index| {
        let (entry, kind) = sources[index];
        let mut found = Vec::new();
        let mut add = |name: &str, data: &[u8]| {
            if let Some(paths) = material_paths(data) {
                let flver = if name.is_empty() { &entry.name } else { name.rsplit(['\\', '/']).next().unwrap_or(name) };
                let of = MaterialUse {
                    container: entry.path.as_str().to_owned(),
                    container_name: entry.name.clone(),
                    kind: kind.to_owned(),
                    flver: flver.to_owned(),
                };
                let mut names = HashMap::new();
                paths.iter().map(|path| short_name(path)).for_each(|name| {
                    names.entry(name_key(name)).or_insert_with(|| name.to_owned());
                });
                found.push((Arc::new(of), names));
            }
            ControlFlow::Continue(())
        };
        let read = model.files.fs().try_read(&entry.path).and_then(|data| match data {
            Some(data) => containers.each_file(&data, &FLVERS, &mut add).map(|_| ()),
            None => Ok(()),
        });
        if let Err(error) = read {
            tracing::error!("{}: {error}", text("MAT_Usage_Failed_Source", &[entry.path.as_str()]));
        }
        found
    })?;

    let mut found: Vec<_> = found.into_iter().flatten().collect();
    found.sort_by(|(a, _), (b, _)| {
        a.kind.cmp(&b.kind).then_with(|| culture_order(&a.container_name, &b.container_name))
    });
    let flvers = found.len();
    let mut uses = BTreeMap::<Vec<u16>, Material>::new();
    for (of, names) in found {
        for (key, name) in names {
            uses.entry(key).or_insert_with(|| Material { name, uses: Vec::new() }).uses.push(of.clone());
        }
    }
    let scan = Scan::new(now(), false, (sources.len(), flvers), uses);
    let json = scan.to_json()?;
    let names = scan.uses.len();
    let state = super::finish(cx, |project| {
        let usage = project.parts.get_mut::<MaterialUsage>()?;
        usage.scan = Some(scan);
        Ok(usage.state())
    })?;
    if let Err(error) = write_cache(&model.files, FILE, &json) {
        tracing::error!("{}: {error}", text("MAT_Usage_Failed_Save", &[FILE]));
    }
    let counts = [flvers, sources.len(), names].map(|count| count.to_string());
    tracing::info!("{}", text("MAT_Usage_Scanned", &[&counts[0], &counts[1], &counts[2]]));
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::{model_name, Scan};

    #[test]
    fn a_kept_scan_is_the_file_of_csharp() {
        let text = include_str!("../../tests/fixtures/core/Usage.json");
        let scan = Scan::kept(serde_json::from_str(text).unwrap(), false);
        assert_eq!(scan.to_json().unwrap(), text);
    }

    #[test]
    fn a_model_has_the_name_of_its_file_without_extensions() {
        assert_eq!(model_name(r"N:\a.b\c1000.flver.dcx"), "c1000");
        assert_eq!(model_name("c1000"), "c1000");
    }
}
