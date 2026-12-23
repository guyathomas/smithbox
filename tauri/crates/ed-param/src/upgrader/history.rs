//! The files that upgrades are made from: the diffs, and copies of the game's regulation (`RegulationHistory.cs`).
//!
//! Diffs come with the program (`Assets/PARAM/<game>/Upgrader Diffs`) or are made by the user, whose folder for each game
//! has them in `Diffs` and the copies in `Snapshots/<version>`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::{fs, io};

use sb_contract::{AppError, ErrorCode, InFile, Project, ProjectType, Result, TaskContext};
use sb_params::parse_integer;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{ProjectFiles, VfsPath};
use sb_settings::{write_file, AppData, Assets, Localization, Settings};

use super::chain::{find_chain, Step};
use super::diff::RegulationDiff;
use super::loader::{regulation_game, Context};
use super::shown;
use crate::bank::ParamBanks;

pub const REGULATION: &str = "regulation.bin";

/// Where the user's files are, as a service, so that tests don't get to the real ones.
#[derive(Default)]
pub struct LocalFolder(Option<PathBuf>);

impl LocalFolder {
    /// Another one than `Param Upgrader` in the app data.
    pub fn at(folder: impl Into<PathBuf>) -> Self {
        Self(Some(folder.into()))
    }

    fn path(&self) -> PathBuf {
        self.0.clone().unwrap_or_else(|| AppData::root().join("Param Upgrader"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffFile {
    pub step: Step,
    pub path: PathBuf,
}

/// A copy of the game's regulation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub version: u64,
    pub path: PathBuf,
}

/// The files for one game.
#[derive(Clone)]
pub struct History {
    game: ProjectType,
    local: Arc<LocalFolder>,
}

impl History {
    /// `Unsupported` when the game's params can't be upgraded.
    pub fn of(project: &Project) -> Result<Self> {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let local = project.shared.service::<LocalFolder>().filter(|_| regulation_game(game).is_some());
        let not_supported = || project.shared.get::<Localization>().get("PARAM_Upgrader_Not_Supported").to_owned();
        Ok(Self { game, local: local.ok_or_else(|| AppError::unsupported(not_supported()))? })
    }

    fn bundled(&self) -> PathBuf {
        Assets::path("PARAM").join(self.game.folder()).join("Upgrader Diffs")
    }

    /// Of the diffs that the user makes.
    pub fn diff_folder(&self) -> PathBuf {
        self.local.path().join(self.game.folder()).join("Diffs")
    }

    fn snapshot_folder(&self) -> PathBuf {
        self.local.path().join(self.game.folder()).join("Snapshots")
    }

    fn snapshot_path(&self, version: u64) -> PathBuf {
        self.snapshot_folder().join(version.to_string()).join(REGULATION)
    }

    /// Those that come with the program are first, so that they count when the user has one for the same step.
    fn diffs(&self) -> Result<Vec<DiffFile>> {
        let mut diffs = diffs_in(&self.bundled())?;
        diffs.extend(diffs_in(&self.diff_folder())?);
        Ok(diffs)
    }

    /// The files of the diffs from one version to another, the oldest first. The error inside is the version that no diff
    /// leads to.
    pub fn chain(&self, from: u64, to: u64) -> Result<Result<Vec<DiffFile>, u64>> {
        let diffs = self.diffs()?;
        let steps: Vec<_> = diffs.iter().map(|diff| diff.step).collect();
        let chain = find_chain(&steps, from, to);
        Ok(chain.map(|chain| chain.into_iter().map(|index| diffs[index].clone()).collect()))
    }

    /// By version.
    pub fn snapshots(&self) -> Result<Vec<Snapshot>> {
        let folder = self.snapshot_folder();
        let mut snapshots = Vec::new();
        for name in names(&folder)? {
            let Ok(version) = parse_integer(&name) else { continue };
            let path = folder.join(&name).join(REGULATION);
            if path.is_file() {
                snapshots.push(Snapshot { version, path });
            }
        }
        snapshots.sort_by_key(|snapshot| snapshot.version);
        Ok(snapshots)
    }

    /// Where it is now.
    pub fn save_diff(&self, step: Step, json: &str) -> Result<PathBuf> {
        let path = self.diff_folder().join(format!("{}-{}.json", step.from, step.to));
        write_file(&path, json.as_bytes())?;
        Ok(path)
    }
}

impl DiffFile {
    pub fn read(&self, words: &Localization) -> Result<RegulationDiff> {
        let data = fs::read(&self.path).in_file(&self.path)?;
        let diff = RegulationDiff::from_json(&data, words).in_file(&self.path)?;
        if (Step { from: diff.from_version, to: diff.to_version }) != self.step {
            let message = words.get("PARAM_Upgrader_Error_Diff_Name");
            return Err(AppError::invalid(message)).in_file(&self.path);
        }
        Ok(diff)
    }

    fn at(folder: &Path, name: &str) -> Option<Self> {
        let (stem, extension) = name.rsplit_once('.')?;
        let (from, to) = stem.split_once('-')?;
        let version = |text: &str| {
            let is_number = text.bytes().all(|byte| byte.is_ascii_digit());
            text.parse().ok().filter(|_| is_number)
        };
        let step = Step { from: version(from)?, to: version(to)? };
        extension.eq_ignore_ascii_case("json").then(|| Self { step, path: folder.join(name) })
    }
}

fn diffs_in(folder: &Path) -> Result<Vec<DiffFile>> {
    Ok(names(folder)?.iter().filter_map(|name| DiffFile::at(folder, name)).collect())
}

/// What is in a folder, in order. None when it isn't there.
fn names(folder: &Path) -> Result<Vec<String>> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries.in_file(folder)?,
    };
    let mut names = Vec::new();
    for entry in entries {
        names.extend(entry.in_file(folder)?.file_name().into_string().ok());
    }
    names.sort_unstable();
    Ok(names)
}

/// The game's own one, not the project's.
pub fn game_regulation(files: &ProjectFiles, words: &Localization) -> Result<Arc<[u8]>> {
    let data = files.vanilla().try_read(&VfsPath::new(REGULATION)?)?;
    data.ok_or_else(|| AppError::not_found(words.get("PARAM_Upgrader_Error_No_Game_Regulation")))
}

/// Keeps a copy of the game's regulation while no diff leads on from its version. After an update of the game it is what the
/// next diff is made from. A copy that can't be made is only in the log.
pub fn keep_regulation(cx: &TaskContext) {
    let words = cx.shared().get::<Localization>();
    match keep(cx, &words) {
        Ok(Some(version)) => {
            tracing::info!("{}", words.format("PARAM_Upgrader_Log_Snapshot_Taken", &[&shown(version)]))
        }
        Ok(None) => {}
        Err(error) if matches!(error.code, ErrorCode::Cancelled | ErrorCode::Unsupported) => {}
        Err(error) => tracing::warn!("{}\n{error}", words.get("PARAM_Upgrader_Log_Snapshot_Failed")),
    }
}

/// The version that was copied.
fn keep(cx: &TaskContext, words: &Localization) -> Result<Option<u64>> {
    let (history, version, files, context) = cx.read(|project| {
        let is_wanted = project.shared.get::<Settings>().param_editor.ParamEditor_Upgrader_Keep_Regulation_Snapshots;
        let version = if is_wanted { project.parts.get::<ParamBanks>()?.vanilla.version() } else { 0 };
        let files = project.parts.get::<ProjectModel>()?.files.clone();
        Ok((History::of(project)?, version, files, Context::of(project)?))
    })?;
    let leads_on = |diffs: Vec<DiffFile>| diffs.iter().any(|diff| diff.step.from == version);
    if version == 0 || leads_on(diffs_in(&history.bundled())?) || leads_on(diffs_in(&history.diff_folder())?) {
        return Ok(None);
    }
    let path = history.snapshot_path(version);
    if path.is_file() {
        return Ok(None);
    }
    let data = game_regulation(&files, words)?;
    // The game can have been updated since its params were read
    if context.read_binder(&data)?.1 != version {
        return Ok(None);
    }
    write_file(&path, &data)?;
    Ok(Some(version))
}
