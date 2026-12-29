//! Keep the .NET lineage file readable by either application. Read it on
//! demand. A corrupt or concurrently replaced file is never overwritten.
use super::{colour::Shift, fork::Names, names::Layout};
use sb_contract::{AppError, InFile, Project, Result};
use sb_project::project_model::ProjectModel;
use sb_settings::settings::{stage_file, StagedFile};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::PathBuf};
use ts_rs::TS;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "PascalCase")]
pub(super) struct Record {
    pub variant: String,
    pub source: String,
    pub created: String,
    #[serde(default)]
    pub materials: Names,
    #[serde(default)]
    pub textures: Names,
    #[serde(default)]
    pub texture_sources: Names,
    #[serde(default)]
    pub shifts: BTreeMap<String, Shift>,
    #[serde(flatten)]
    #[ts(skip)]
    pub other: BTreeMap<String, Value>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Records {
    #[serde(default)]
    variants: Vec<Record>,
    #[serde(flatten)]
    other: BTreeMap<String, Value>,
}

pub(super) struct Lineage {
    path: PathBuf,
    bytes: Option<Vec<u8>>,
    records: Records,
}

fn read(path: &PathBuf) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).in_file(path),
    }
}

impl Lineage {
    pub fn load(model: &ProjectModel) -> Result<Self> {
        let path = model.files.root().join(".smithbox").join("Project").join("Asset Variants.json");
        let bytes = read(&path)?;
        let records = if let Some(bytes) = &bytes {
            let text = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
            serde_json::from_slice::<Records>(text)
                .map_err(|e| AppError::invalid(format!("Cannot read {}: {e}", path.display())))?
        } else {
            Records::default()
        };
        Ok(Self { path, bytes, records })
    }
    pub fn find(&self, name: &str) -> Option<&Record> {
        self.records.variants.iter().find(|v| v.variant.eq_ignore_ascii_case(name))
    }
    pub fn children(&self, name: &str) -> Vec<String> {
        self.records
            .variants
            .iter()
            .filter(|r| r.source.eq_ignore_ascii_case(name))
            .map(|v| v.variant.clone())
            .collect()
    }
    pub fn add(&mut self, record: Record) {
        self.records.variants.retain(|v| !v.variant.eq_ignore_ascii_case(&record.variant));
        self.records.variants.push(record);
    }
    pub fn update(&mut self, name: &str) -> Result<&mut Record> {
        self.records
            .variants
            .iter_mut()
            .find(|v| v.variant.eq_ignore_ascii_case(name))
            .ok_or_else(|| AppError::not_found("Variant record not found"))
    }
    pub fn prepare(self) -> Result<Prepared> {
        let bytes = serde_json::to_vec_pretty(&self.records).map_err(|e| AppError::invalid(e.to_string()))?;
        let staged = stage_file(&self.path, &bytes)?;
        Ok(Prepared { path: self.path, old: self.bytes, staged })
    }
}

pub(super) struct Prepared {
    path: PathBuf,
    old: Option<Vec<u8>>,
    staged: StagedFile,
}
impl Prepared {
    pub fn check(&self) -> Result<()> {
        if read(&self.path)? != self.old {
            return Err(AppError::conflict("The variant list changed"));
        }
        Ok(())
    }
    pub fn commit(self) -> Result<()> {
        self.check()?;
        self.staged.commit(self.old.is_some())
    }
}

#[derive(Serialize, TS)]
pub(super) struct Family {
    pub layout: Layout,
    pub console: bool,
    pub record: Option<Record>,
    pub children: Vec<String>,
}

pub(super) fn family(p: &Project, name: String) -> Result<Family> {
    let model = p.parts.get::<ProjectModel>()?;
    let layout =
        Layout::of(model.descriptor.project_type).ok_or_else(|| AppError::refused("This game has no variants"))?;
    let name = layout.normalize(&name)?;
    let lineage = Lineage::load(model)?;
    let console = model.descriptor.project_type == sb_contract::ProjectType::BB;
    Ok(Family { layout, console, record: lineage.find(&name).cloned(), children: lineage.children(&name) })
}
