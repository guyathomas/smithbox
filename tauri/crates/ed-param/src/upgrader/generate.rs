//! Makes the diff for a version of the game that the program has none for yet.

use std::fs;
use std::path::PathBuf;

use sb_contract::{AppError, ErrorCode, InFile, Registry, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::ProjectFiles;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::build::build;
use super::chain::Step;
use super::commands::{failed, Upgrades};
use super::history::{game_regulation, History};
use super::loader::{Context, Regulation};
use super::shown;

pub fn register(r: &mut Registry) {
    r.task("param/upgrade/snapshots", |cx, (): ()| snapshots(&cx));
    r.task("param/upgrade/generate", |cx, args: Generate| generate(&cx, &args));
    r.task("param/upgrade/folder", |cx, (): ()| folder(&cx));
}

/// A copy of the game's regulation from before an update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct KeptRegulation {
    /// Such as `11601000`.
    pub version: String,
    /// Such as `1.16.0.1000`.
    pub text: String,
}

/// By version.
fn snapshots(cx: &TaskContext) -> Result<Vec<KeptRegulation>> {
    let snapshots = cx.read(History::of)?.snapshots()?;
    let kept = |version: u64| KeptRegulation { version: version.to_string(), text: shown(version) };
    Ok(snapshots.into_iter().map(|snapshot| kept(snapshot.version)).collect())
}

/// Where a regulation is taken from.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum RegulationSource {
    Game,
    /// [`KeptRegulation::version`]
    Snapshot {
        version: String,
    },
    File {
        path: PathBuf,
    },
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "GenerateDiff")]
pub struct Generate {
    pub older: RegulationSource,
    pub newer: RegulationSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "GeneratedDiff")]
pub struct Generated {
    /// What was made, and where it is.
    pub text: String,
    /// What the user should know about it.
    pub notes: Vec<String>,
}

/// Makes a diff and keeps what came of it.
fn generate(cx: &TaskContext, args: &Generate) -> Result<()> {
    let made = make(cx, args);
    let was_cancelled = made.as_ref().is_err_and(|error| error.code == ErrorCode::Cancelled);
    let generated = (!was_cancelled).then(|| made.clone());
    // It only fails when the project was closed, so that nobody asks any more
    let _ = cx.uncancellable().edit(|project| {
        let upgrades = Upgrades::get_mut(project);
        if made.is_ok() {
            // It may be the step that was missing
            upgrades.missing = None;
        }
        upgrades.generated = generated;
        Ok(())
    });
    made.map(drop)
}

fn make(cx: &TaskContext, args: &Generate) -> Result<Generated> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("PARAM_Upgrader_Generator_Status_Working"));
    let (history, context, files) = cx.read(|project| {
        let files = project.parts.get::<ProjectModel>()?.files.clone();
        Ok((History::of(project)?, Context::of(project)?, files))
    })?;
    let read = |source| read(&history, &files, &words, source);
    let (older, newer) = (read(&args.older)?, read(&args.newer)?);

    let failed = |error| failed(error, &words, "PARAM_Upgrader_Generator_Status_Failed", None);
    let older = Regulation::read(&older, &context).map_err(failed)?;
    cx.progress(1, 5)?;
    let newer = Regulation::read(&newer, &context).map_err(failed)?;
    cx.progress(2, 5)?;
    let (from, to) = (shown(older.version), shown(newer.version));
    if older.version >= newer.version {
        return Err(AppError::invalid(words.format("PARAM_Upgrader_Generator_Error_Order", &[&from, &to])));
    }
    let built = build(&older, &newer, "User", &context, &cx.part(0.4, 1.0)).map_err(failed)?;
    let step = Step { from: older.version, to: newer.version };
    let path = history.save_diff(step, &built.json).map_err(failed)?;

    let of = |version: &str, warnings: Vec<String>| {
        warnings.into_iter().map(|warning| format!("{version}: {warning}")).collect::<Vec<_>>()
    };
    let notes = [of(&from, older.warnings), of(&to, newer.warnings), built.notes].concat();
    let text = words.format("PARAM_Upgrader_Generator_Status_Done", &[&from, &to, &path.display().to_string()]);
    tracing::info!("{text}");
    Ok(Generated { text, notes })
}

fn read(history: &History, files: &ProjectFiles, words: &Localization, source: &RegulationSource) -> Result<Vec<u8>> {
    let nothing = || AppError::not_found(words.get("PARAM_Upgrader_Generator_Error_No_Source"));
    let path = match source {
        RegulationSource::Game => return Ok(game_regulation(files, words)?.to_vec()),
        RegulationSource::Snapshot { version } => {
            let mut snapshots = history.snapshots()?.into_iter();
            snapshots.find(|snapshot| snapshot.version.to_string() == *version).ok_or_else(nothing)?.path
        }
        RegulationSource::File { path } => path.clone(),
    };
    match path.is_file() {
        true => fs::read(&path).in_file(&path),
        false => Err(nothing()),
    }
}

/// The folder of the diffs that the user makes, which is there afterwards.
fn folder(cx: &TaskContext) -> Result<PathBuf> {
    let folder = cx.read(History::of)?.diff_folder();
    fs::create_dir_all(&folder).in_file(&folder)?;
    Ok(folder)
}
