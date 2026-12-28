use super::scan;
use parking_lot::Mutex;
use sb_contract::{AppError, InFile, Result};
use sb_project::vfs::{ProjectFiles, VfsPath};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Component, Path, PathBuf},
};
use ts_rs::TS;

#[derive(Debug, Default, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "PascalCase")]
pub(super) struct ReleaseSettings {
    pub output_folder: String,
    pub archive_name: String,
    pub root_folder: String,
    pub exclude_patterns: Vec<String>,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub(super) struct ReleasePlan {
    pub settings: ReleaseSettings,
    pub folder: String,
    pub target: String,
    // Keep the user's spelling for display. Work on the folders that were
    // resolved when the plan was checked, including for temporary cleanup.
    #[serde(skip)]
    pub source: PathBuf,
    #[serde(skip)]
    pub destination: PathBuf,
    /// The nearest output ancestor that existed when the destination was reviewed.
    #[serde(skip)]
    pub output_ancestor: PathBuf,
    pub prefix: String,
    pub inside: bool,
    pub exists: bool,
    /// Length of the archive on disk, independent of its uncompressed inputs.
    #[serde(serialize_with = "scan::as_text")]
    #[ts(type = "string")]
    pub bytes: u64,
    pub version: String,
}

/// Keep the fields editable if the saved output folder can no longer be used.
#[derive(Debug, Serialize, TS)]
pub(super) enum ReleaseInfo {
    Ready(ReleasePlan),
    Unavailable { settings: ReleaseSettings, error: AppError },
}

impl ReleaseInfo {
    pub fn load(files: &ProjectFiles, project: &str) -> Result<Self> {
        let settings = ReleaseSettings::load(files)?;
        Ok(match settings.clone().plan(files.root(), project) {
            Ok(plan) => Self::Ready(plan),
            Err(error) => Self::Unavailable { settings, error },
        })
    }
}

#[derive(Deserialize, TS)]
pub(super) struct ConfigureRelease {
    pub before: ReleaseSettings,
    pub after: ReleaseSettings,
}

const SETTINGS: &str = ".smithbox/Project/Release.json";

// Newer editors can add settings. Keep those keys on disk without exposing them as editable fields.
#[derive(Default, Deserialize, Serialize, PartialEq)]
struct SettingsFile {
    #[serde(flatten)]
    settings: ReleaseSettings,
    #[serde(flatten)]
    other: BTreeMap<String, serde_json::Value>,
}

impl SettingsFile {
    fn load(files: &ProjectFiles) -> Result<Self> {
        let path = VfsPath::new(SETTINGS)?;
        files.check_unlinked(&path)?;
        let Some(bytes) = files.project().try_read(&path)? else { return Ok(Self::default()) };
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
        Ok(serde_json::from_slice::<Option<Self>>(bytes).in_file(SETTINGS)?.unwrap_or_default())
    }
}

impl ReleaseSettings {
    pub fn load(files: &ProjectFiles) -> Result<Self> {
        Ok(SettingsFile::load(files)?.settings)
    }

    pub fn file_name(&self, project: &str) -> String {
        let value = self.archive_name.trim();
        let mut name = if value.is_empty() { project.to_owned() } else { value.to_owned() };
        if name.to_ascii_lowercase().ends_with(".zip") {
            name.truncate(name.len() - 4);
        }
        name = name.replace(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c), "_");
        if name.trim().is_empty() {
            name = "Release".into();
        }
        format!("{name}.zip")
    }

    pub fn prefix(&self) -> String {
        self.root_folder
            .replace('\\', "/")
            .trim()
            .split('/')
            .filter(|part| !matches!(*part, "" | "." | ".."))
            .collect::<Vec<_>>()
            .join("/")
    }

    pub fn plan(self, root: &Path, name: &str) -> Result<ReleasePlan> {
        self.plan_in(root, name, None)
    }

    pub fn plan_in(self, root: &Path, name: &str, reviewed_ancestor: Option<&Path>) -> Result<ReleasePlan> {
        let folder = if self.output_folder.trim().is_empty() {
            root.parent().unwrap_or(root).to_owned()
        } else {
            std::path::absolute(self.output_folder.trim()).in_file(&self.output_folder)?
        };
        let prefix = self.prefix();
        let (resolved, existing) = resolve(&folder)?;
        // Staging a ZIP can create the last few directories. Recheck the same ancestor on every retry.
        let output_ancestor = reviewed_ancestor.unwrap_or(&existing);
        if !resolved.starts_with(output_ancestor) {
            return Err(AppError::conflict("The output folder changed. Check the destination again."));
        }
        let source = root.canonicalize().in_file(root)?;
        let inside = resolved.starts_with(&source);
        let file = self.file_name(name);
        let target = folder.join(&file);
        let destination = resolved.join(file);
        let mut version = DefaultHasher::new();
        super::folder_id(output_ancestor)?.hash(&mut version);
        (&self, &source, super::folder_id(&source)?, &destination, &target).hash(&mut version);
        let (exists, bytes) = match destination.symlink_metadata() {
            Ok(meta) => {
                if meta.is_file() && !scan::link(&meta) {
                    Some(scan::file_revision(&destination, &meta)?).hash(&mut version);
                } else {
                    None::<u64>.hash(&mut version);
                }
                (true, meta.len())
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (false, 0),
            Err(e) => return Err(e).in_file(&target),
        };
        Ok(ReleasePlan {
            settings: self,
            folder: folder.display().to_string(),
            target: target.display().to_string(),
            source,
            destination,
            output_ancestor: output_ancestor.to_owned(),
            prefix,
            inside,
            exists,
            bytes,
            version: format!("{:016x}", version.finish()),
        })
    }
}

// Canonicalize the part that already exists so that an output link into the project needs confirmation too.
fn resolve(path: &Path) -> Result<(PathBuf, PathBuf)> {
    if path.components().any(|c| c == Component::ParentDir) {
        return Err(AppError::invalid("Choose an output folder without '..' in the path"));
    }
    for ancestor in path.ancestors() {
        if ancestor.try_exists().in_file(ancestor)? {
            let rest = path.strip_prefix(ancestor).map_err(|_| AppError::invalid("Invalid output folder"))?;
            let resolved = fs::canonicalize(ancestor).in_file(ancestor)?;
            if !fs::metadata(&resolved).in_file(&resolved)?.is_dir() {
                return Err(AppError::invalid("Choose a folder for the release output")
                    .with_details(resolved.display().to_string()));
            }
            let folder = if rest.as_os_str().is_empty() { resolved.clone() } else { resolved.join(rest) };
            return Ok((folder, resolved));
        }
    }
    Err(AppError::invalid("The output folder has no accessible parent").with_details(path.display().to_string()))
}

impl ConfigureRelease {
    pub fn save(self, files: &ProjectFiles, project: &str, check: impl Fn() -> Result<()>) -> Result<ReleasePlan> {
        static WRITING: Mutex<()> = Mutex::new(());
        let _guard = WRITING.lock();
        check()?;
        let current = SettingsFile::load(files)?;
        if current.settings != self.before {
            return Err(AppError::conflict("Release settings changed. Reload the settings before editing them."));
        }
        let settings = ReleaseSettings {
            output_folder: self.after.output_folder.trim().into(),
            archive_name: self.after.archive_name.trim().into(),
            root_folder: self.after.root_folder.trim().into(),
            exclude_patterns: self
                .after
                .exclude_patterns
                .iter()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect(),
        };
        let plan = settings.plan(files.root(), project)?;
        if plan.settings != self.before {
            let path = VfsPath::new(SETTINGS)?;
            let data = serde_json::to_vec_pretty(&SettingsFile {
                settings: plan.settings.clone(),
                other: current.other.clone(),
            })?;
            files.write_settings_if(&path, &data, || {
                check()?;
                if SettingsFile::load(files)? != current {
                    return Err(AppError::conflict(
                        "Release settings changed. Reload the settings before editing them.",
                    ));
                }
                Ok(())
            })?;
        }
        Ok(plan)
    }
}
