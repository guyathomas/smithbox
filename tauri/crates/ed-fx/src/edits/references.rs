//! The effects that time acts and maps use (`FxExternalReferences.cs`). Reading them all takes minutes, so it is only done
//! when asked, and kept in `.smithbox/Project/FX/References.json` for the next time.

use chrono::{DateTime, Utc};
use ed_tae::tae_data::{read_time_acts, Reading, SourceKind, SourceRules, TimeActAssets, TimeActBanks, TimeActDef};
use ed_tae::tae_edit::event_label;
use sb_contract::{AppError, ErrorCode, Part, Project, Result, TaskContext};
use sb_fields::Value;
use sb_maps::meta::{MapData, MapMeta};
use sb_maps::query_core::{self, Entry, FieldRef, MapAccess, QueryFilter, QueryLevel, QueryMatch};
use sb_project::kept_scan::{has_newer, now, read_time, time_text};
use sb_project::project_model::names::culture_order;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{ProjectFiles, Text, VfsPath, WriteOptions};
use sb_scripts::tae::ParamValue;
use sb_settings::{json, Settings};
use serde::{Deserialize, Serialize, Serializer};
use std::sync::Arc;
use ts_rs::TS;

use super::text_of;

/// A use of an effect outside of the binders with effects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "PascalCase")]
#[ts(rename = "FxExternalUse")]
pub struct ExternalUse {
    pub id: i32,
    /// `TAE` or `MSB`.
    pub kind: String,
    /// The character, asset or map.
    pub source: String,
    pub label: String,
    /// Opens it. None for what no command finds.
    pub command: Option<String>,
}

fn write_time<S: Serializer>(time: &DateTime<Utc>, to: S) -> std::result::Result<S::Ok, S::Error> {
    to.serialize_str(&time_text(*time))
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Kept {
    #[serde(serialize_with = "write_time", deserialize_with = "read_time")]
    scanned_at: DateTime<Utc>,
    #[serde(default)]
    sources: usize,
    #[serde(default)]
    uses: Vec<ExternalUse>,
}

/// What the last scan found, of this session or an earlier one.
#[derive(Debug, Default)]
pub struct FxReferences {
    kept: Option<Kept>,
    is_stale: bool,
}

impl Part for FxReferences {}

/// For the page: when it was, and how much was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxReferenceScan")]
pub struct ReferenceScan {
    /// In UTC, as `2025-01-31T12:00:00Z`.
    pub scanned_at: String,
    pub sources: usize,
    pub uses: usize,
    /// A time act or map of the project is newer.
    pub is_stale: bool,
}

fn path() -> Result<VfsPath> {
    VfsPath::new("/.smithbox/Project/FX/References.json")
}

fn is_stale(files: &ProjectFiles, time: DateTime<Utc>) -> bool {
    let is_meant = |path: &str| path.contains(".anibnd") || path.contains(".msb");
    ["chr", "asset", "obj", "map"].iter().any(|folder| has_newer(&files.root().join(folder), time, is_meant))
}

impl FxReferences {
    /// Reads what an earlier session found. A file that can't be read is in the log, and as if there were none.
    fn of(project: &mut Project) -> Result<&Self> {
        if project.parts.get::<Self>().is_err() {
            let files = &project.parts.get::<ProjectModel>()?.files;
            let read = || -> Result<Option<Kept>> {
                let Some(data) = files.project().try_read(&path()?)? else { return Ok(None) };
                json::from_str(&json::decode(&data))
            };
            let kept = read().unwrap_or_else(|error| {
                tracing::error!("{} {error}", text_of(project)("FX_References_Failed_Load", &["References.json"]));
                None
            });
            let is_stale = kept.as_ref().is_some_and(|kept| is_stale(files, kept.scanned_at));
            project.parts.insert(Self { kept, is_stale });
        }
        project.parts.get()
    }

    /// None if there never was a scan.
    pub fn scan_info(project: &mut Project) -> Result<Option<ReferenceScan>> {
        let Self { kept, is_stale } = Self::of(project)?;
        Ok(kept.as_ref().map(|kept| ReferenceScan {
            scanned_at: time_text(kept.scanned_at),
            sources: kept.sources,
            uses: kept.uses.len(),
            is_stale: *is_stale,
        }))
    }

    pub fn uses(project: &mut Project, id: i32) -> Result<Vec<ExternalUse>> {
        let uses = Self::of(project)?.kept.iter().flat_map(|kept| &kept.uses);
        Ok(uses.filter(|found| found.id == id).cloned().collect())
    }
}

/// An id that an effect can have.
fn effect_id(value: i128) -> Option<i32> {
    i32::try_from(value).ok().filter(|id| *id > 0)
}

/// A binder with time acts.
struct Source {
    name: String,
    path: VfsPath,
    rules: SourceRules,
    def: Option<Arc<TimeActDef>>,
}

struct Scan {
    files: ProjectFiles,
    text: Text,
    time_acts: Option<(Vec<Source>, Reading)>,
    /// Only while the Map Editor is there.
    meta: Option<Arc<MapMeta>>,
    model: ProjectModel,
    options: sb_containers::ReadOptions,
}

impl Scan {
    fn of(project: &Project) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?.clone();
        let time_acts = match (project.parts.get::<TimeActBanks>(), project.parts.get::<TimeActAssets>()) {
            (Ok(banks), Ok(assets)) => {
                let kinds = [SourceKind::Character, SourceKind::Asset, SourceKind::Behavior];
                let sources = kinds.into_iter().flat_map(|kind| {
                    let mut sources: Vec<_> = banks.sources(kind).collect();
                    sources.sort_by(|a, b| culture_order(&a.name, &b.name));
                    sources
                });
                let source = |source: &ed_tae::tae_data::TimeActSource| Source {
                    name: source.name.clone(),
                    path: source.path.clone(),
                    rules: source.rules,
                    def: assets.def(&source.name).cloned(),
                };
                Some((sources.map(source).collect(), Reading::of(project)?))
            }
            _ => None,
        };
        Ok(Self {
            files: model.files.clone(),
            text: text_of(project),
            time_acts,
            meta: project.parts.get::<MapData>().ok().map(|data| data.meta.clone()),
            options: sb_maps::read::read_options(model.descriptor.project_type, &project.shared.get::<Settings>()),
            model,
        })
    }

    fn failed(&self, source: &str, error: &AppError) {
        tracing::error!("{} {error}", (self.text)("FX_References_Failed_Source", &[source]));
    }
}

/// Looks through every time act and map as they are saved. Those that can't be read are in the log. Which of the two are
/// searched depends on the editors that are loaded.
pub fn scan(cx: &TaskContext) -> Result<ReferenceScan> {
    let scan = cx.read(Scan::of)?;
    let maps = scan.meta.as_ref().map(|_| query_core::all_sources(&scan.model, None)).unwrap_or_default();
    let maps = if sb_maps::read::MapFile::is_supported(scan.model.descriptor.project_type) { maps } else { Vec::new() };
    let time_acts = scan.time_acts.as_ref().map(|(sources, _)| sources.as_slice()).unwrap_or_default();
    if scan.time_acts.is_none() && scan.meta.is_none() {
        return Err(AppError::not_loaded((scan.text)("FX_ReferencesTool_External_Unavailable", &[])));
    }
    let all = time_acts.len() + maps.len();
    let mut uses = Vec::new();
    if let Some((sources, reading)) = &scan.time_acts {
        for (done, source) in sources.iter().enumerate() {
            cx.message(source.name.as_str());
            cx.progress(done, all)?;
            if let Err(error) = in_time_acts(&scan.files, source, reading, &mut uses) {
                scan.failed(&source.name, &error);
            }
        }
    }
    if let Some(meta) = scan.meta.as_ref().filter(|_| !maps.is_empty()) {
        let access =
            MapAccess { project: &scan.model, names: &**meta, editor: None, options: &scan.options, text: &scan.text };
        let from = time_acts.len() as f32 / all as f32;
        let filter = EffectFields(meta.clone());
        let mut add = |found: QueryMatch| uses.extend(in_map(&found));
        let summary = query_core::search(&access, &filter, &maps, 0, &cx.part(from, 1.0), &mut add)?;
        summary.failed.iter().for_each(|failed| scan.failed(&failed.map, &failed.error));
    }
    let kept = Kept { scanned_at: now(), sources: all, uses };
    let data = json::to_line(&kept, json::Encoder::Default)?;
    if let Err(error) = scan.files.write(&path()?, data.as_bytes(), &WriteOptions::NO_COPIES) {
        tracing::error!("{} {error}", (scan.text)("FX_References_Failed_Save", &["References.json"]));
    }
    let (found, sources) = (kept.uses.len().to_string(), all.to_string());
    tracing::info!("{}", (scan.text)("FX_References_Scanned", &[&found, &sources]));
    cx.edit(|project| {
        project.parts.insert(FxReferences { kept: Some(kept), is_stale: false });
        let gone = || AppError::new(ErrorCode::Internal, "What was found is gone");
        FxReferences::scan_info(project)?.ok_or_else(gone)
    })
}

/// The parameters of events that are known to be effects.
fn in_time_acts(files: &ProjectFiles, source: &Source, reading: &Reading, uses: &mut Vec<ExternalUse>) -> Result<()> {
    let Some(def) = &source.def else { return Ok(()) };
    for file in read_time_acts(files.fs(), &source.path, source.rules, &reading.format)? {
        let Some(parsed) = reading.parse(&file) else { continue };
        for animation in &parsed.data.animations {
            let id = source.rules.full_id(file.category, animation.id);
            for event in &animation.events {
                let Some((layout, values)) = def.parameters(event, parsed.data.big_endian) else { continue };
                for (key, parameter) in &layout.parameters {
                    let is_effect = |field: &ed_tae::tae_data::FieldMeta| field.alias == "Particles";
                    if !def.field(event.event_type, &parameter.name).is_some_and(is_effect) {
                        continue;
                    }
                    let Some(effect) = values.get(key).and_then(parameter_id) else { continue };
                    let (name, at) = (&source.name, source.rules.animation_name(id));
                    let event = event_label(Some(def), event.event_type);
                    uses.push(ExternalUse {
                        id: effect,
                        kind: "TAE".to_owned(),
                        source: name.clone(),
                        label: format!("{name}  {at}  {event}.{}", parameter.name),
                        // Only characters are found by their name
                        command: source.rules.is_character().then(|| format!("tae/select/{name}/{id}")),
                    });
                }
            }
        }
    }
    Ok(())
}

fn parameter_id(value: &ParamValue) -> Option<i32> {
    effect_id(match value {
        ParamValue::U8(v) => (*v).into(),
        ParamValue::S8(v) => (*v).into(),
        ParamValue::U16(v) => (*v).into(),
        ParamValue::S16(v) => (*v).into(),
        ParamValue::U32(v) => (*v).into(),
        ParamValue::S32(v) => (*v).into(),
        ParamValue::U64(v) => (*v).into(),
        ParamValue::S64(v) => (*v).into(),
        _ => return None,
    })
}

fn field_id(value: &Value) -> Option<i32> {
    effect_id(match value {
        Value::U8(v) => (*v).into(),
        Value::I8(v) => (*v).into(),
        Value::U16(v) => (*v).into(),
        Value::I16(v) => (*v).into(),
        Value::U32(v) => (*v).into(),
        Value::I32(v) => (*v).into(),
        Value::U64(v) => (*v).into(),
        Value::I64(v) => (*v).into(),
        _ => return None,
    })
}

/// Finds the fields of maps that are known to be effects.
struct EffectFields(Arc<MapMeta>);

impl QueryFilter for EffectFields {
    fn level(&self) -> QueryLevel {
        QueryLevel::Field
    }

    fn match_map(&self, _name: &str, _alias: &str) -> bool {
        true
    }

    fn match_entry(&self, _entry: &Entry) -> bool {
        true
    }

    fn needs_fields(&self) -> bool {
        true
    }

    fn match_field(&self, _entry: &Entry, field: &FieldRef) -> bool {
        let info = field.info();
        self.0.field(&info.owner, &info.property).is_some_and(|field| field.particle_alias)
            && field_id(&field.value()).is_some()
    }
}

fn in_map(found: &QueryMatch) -> Option<ExternalUse> {
    let field = found.field.as_ref()?;
    let (map, entry) = (&found.map.name, &found.entry);
    Some(ExternalUse {
        id: field_id(&field.value)?,
        kind: "MSB".to_owned(),
        source: map.clone(),
        label: format!("{map}  {}  [{}]  {}", entry.name, entry.type_name, field.info.path),
        command: Some(format!("map/select/{map}/{}/{:?}", entry.name, entry.category)),
    })
}
