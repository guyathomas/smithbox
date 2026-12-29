//! Keep the .NET lineage file readable by either application. Read it on
//! demand. A corrupt or concurrently replaced file is never overwritten.
use super::{colour::Shift, fork::Names, names::Layout};
use sb_contract::{AppError, InFile, Project, Result};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{ProjectFiles, Source, VfsPath, WriteOptions};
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

const PATH: &str = ".smithbox/Project/Asset Variants.json";

fn read(path: &PathBuf) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).in_file(path),
    }
}

impl Lineage {
    pub fn file() -> Result<VfsPath> {
        VfsPath::new(PATH)
    }

    pub fn load(model: &ProjectModel) -> Result<Self> {
        let file = Self::file()?;
        // Selection and family queries can refresh together after a swap. Queue
        // these short reads so their exclusive reservations don't look like saves
        // to one another. Writers skip this lock so reads still reject a pending save.
        static READS: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
        let _reader = READS.lock();
        let held = model
            .files
            .try_reserve(std::slice::from_ref(&file))
            .ok_or_else(|| AppError::conflict("The variant list is being saved"))?;
        held.run(|| Self::load_reserved(&model.files, &file))
    }

    /// Keep an existing file's spelling on disk. A new list uses the .NET path.
    fn load_reserved(files: &ProjectFiles, file: &VfsPath) -> Result<Self> {
        let path = match files.project().source(file) {
            Some(Source::Project(actual)) => actual,
            _ => files.root().join(PATH),
        };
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
    fn encoded(&self) -> Result<Vec<u8>> {
        serde_json::to_vec_pretty(&self.records).map_err(|e| AppError::invalid(e.to_string()))
    }

    /// Check the bytes from undo history under the same reservation as the
    /// list. The journal then covers both textures and the updated record.
    pub fn write_shift(
        files: &ProjectFiles,
        changes: &[(&VfsPath, &[u8], &[u8])],
        options: &WriteOptions,
        update: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<()> {
        let list = Self::file()?;
        let paths: Vec<_> = changes.iter().map(|&(path, _, _)| path.clone()).chain([list.clone()]).collect();
        let held = files.try_reserve(&paths).ok_or_else(|| AppError::conflict("The variant files are being saved"))?;
        held.run(|| {
            let review = files.review_write(&paths)?;
            if files.writes_redirected() {
                return Err(AppError::conflict("Cannot change variant files during project recovery"));
            }
            let mut lineage = Self::load_reserved(files, &list)?;
            update(&mut lineage)?;
            let mut written = Vec::with_capacity(paths.len());
            for &(path, previous, next) in changes {
                if files.project().read(path)?.as_ref() != previous {
                    return Err(AppError::conflict(format!("File changed: {path}")));
                }
                written.push((path, next));
            }
            let bytes = lineage.encoded()?;
            written.push((&list, &bytes));
            files.write_reviewed(review, &written, options)
        })
    }

    pub fn prepare(self) -> Result<Prepared> {
        let bytes = self.encoded()?;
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
