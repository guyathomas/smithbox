//! The upgrade in the Tools panel: check, look at the conflicts, apply.

use std::sync::Arc;

use sb_contract::{AppError, DocId, Editor, ErrorCode, Part, Project, Registry, Result, SaveScope, TaskContext};
use sb_edit::{wait_for_saves, Edit};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{ProjectFiles, VfsPath, WriteOptions};
use sb_settings::{Localization, Settings};
use serde::Serialize;
use ts_rs::TS;

use super::chain::{all_versions, upgrade};
use super::conflicts::{ConflictList, ConflictTree};
use super::history::{game_regulation, History, LocalFolder, REGULATION};
use super::loader::{regulation_game, Context, Params, Regulation};
use super::{generate, shown};
use crate::assets::source::in_parallel;
use crate::bank::{replace_regulation, ParamBanks, ParamEditor};

pub fn register(r: &mut Registry) {
    r.service(Arc::new(LocalFolder::default()));
    r.query("param/upgrade", |project, (): ()| state(project));
    r.task("param/upgrade/check", |cx, (): ()| check(&cx));
    r.task("param/upgrade/apply", |cx, (): ()| apply(&cx));
    r.list("param/upgrade/conflicts", Arc::new(ConflictList));
    generate::register(r);
}

/// What came of the last check.
#[derive(Default)]
pub struct Upgrades {
    pub check: Option<Check>,
    /// The version that no diff leads to, when that was the end of it.
    pub missing: Option<u64>,
}

impl Part for Upgrades {}

/// An upgrade that was worked out.
pub struct Check {
    /// The versions it goes through, from that of the project to that of the game.
    versions: Vec<u64>,
    pub conflicts: ConflictTree,
    /// What the project's regulation will have. `None` when it was applied.
    params: Option<Params>,
    /// The params it was made from, and the project's version at that time.
    docs: Vec<DocId>,
    made_at: u32,
}

impl Check {
    fn state(&self, project: &Project) -> CheckState {
        if self.params.is_none() {
            return CheckState::Applied;
        }
        match self.docs.iter().all(|doc| project.check_version(*doc, self.made_at).is_ok()) {
            true => CheckState::Ready,
            false => CheckState::Outdated,
        }
    }
}

/// It changes with every task of `param/upgrade`, and with every change of a param.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Upgrade {
    /// Whether the game's params can be upgraded. If not the rest is empty.
    pub is_supported: bool,
    /// Such as `1.16.0.1000`.
    pub project_version: String,
    pub game_version: String,
    pub is_needed: bool,
    pub check: Option<UpgradeCheck>,
    /// The version that no diff leads to, when that was the end of the last check.
    pub missing: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct UpgradeCheck {
    /// The versions it goes through, from that of the project to that of the game.
    pub versions: Vec<String>,
    pub conflicts: usize,
    pub state: CheckState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "UpgradeCheckState")]
pub enum CheckState {
    Ready,
    /// The params were changed since.
    Outdated,
    Applied,
}

fn state(project: &Project) -> Result<Upgrade> {
    let banks = project.parts.get::<ParamBanks>()?;
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let upgrades = project.parts.get::<Upgrades>().ok();
    let (ours, newest) = (banks.primary.version(), banks.vanilla.version());
    let is_needed = regulation_game(game).is_some() && ours < newest;
    let check = upgrades.and_then(|upgrades| upgrades.check.as_ref());
    Ok(Upgrade {
        is_supported: regulation_game(game).is_some(),
        project_version: shown(ours),
        game_version: shown(newest),
        is_needed,
        check: check.map(|check| UpgradeCheck {
            versions: check.versions.iter().copied().map(shown).collect(),
            conflicts: check.conflicts.count(),
            state: check.state(project),
        }),
        missing: upgrades.and_then(|upgrades| upgrades.missing).filter(|_| is_needed).map(shown),
    })
}

/// Works out the upgrade. When a step is missing that is in [`Upgrade::missing`] afterwards, and no error.
fn check(cx: &TaskContext) -> Result<()> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("PARAM_Upgrader_Status_Preparing"));
    let log = words.get("PARAM_Upgrader_Conflict_Check_Failed");
    prepare(cx, &words).map_err(|error| failed(error, &words, "PARAM_Upgrader_Status_Failed", Some(log)))
}

fn prepare(cx: &TaskContext, words: &Localization) -> Result<()> {
    let (history, context, files, from, to) = cx.read(|project| {
        let banks = project.parts.get::<ParamBanks>()?;
        let files = project.parts.get::<ProjectModel>()?.files.clone();
        Ok((History::of(project)?, Context::of(project)?, files, banks.primary.version(), banks.vanilla.version()))
    })?;
    if from >= to {
        return Err(AppError::refused(words.get("PARAM_Upgrader_No_Upgrade_Needed")));
    }
    let (ours, vanilla, docs, made_at) = cx.edit(|project| {
        *project.parts.get_or_default::<Upgrades>() = Upgrades::default();
        project.take_back()?;
        let banks = project.parts.get::<ParamBanks>()?;
        let ours: Params = banks.primary.regulation_params().map(|(doc, param)| (doc.name.clone(), param)).collect();
        let docs: Vec<_> = banks.primary.regulation_params().map(|(doc, _)| doc.id).collect();
        let vanilla: Params = banks.vanilla.regulation_params().map(|(doc, param)| (doc.name.clone(), param)).collect();
        Ok((ours, vanilla, docs, project.version()))
    })?;

    let chain = match history.chain(from, to)? {
        Ok(chain) => chain,
        Err(missing) => {
            return cx.edit(|project| {
                project.parts.get_or_default::<Upgrades>().missing = Some(missing);
                Ok(())
            });
        }
    };
    let game = Regulation::read(&game_regulation(&files, words)?, &context)?;
    if game.version != to {
        return Err(other_version(words, to));
    }
    cx.progress(2, 10)?;
    let diffs = in_parallel(&chain, |file| file.read(words)).into_iter().collect::<Result<Vec<_>>>()?;
    cx.progress(3, 10)?;

    let mut versions = all_versions(game.params, &diffs, &context, &cx.part(0.3, 0.7))?;
    // The same params, which are in memory already
    for (name, param) in versions.last_mut().into_iter().flatten() {
        if let Some(loaded) = vanilla.get(name) {
            param.clone_from(loaded);
        }
    }
    let (params, conflicts) = upgrade(ours, &diffs, &versions, &cx.part(0.7, 1.0))?;

    cx.edit(|project| {
        let conflicts = ConflictTree::new(conflicts, |count| project.ids(count));
        let versions = std::iter::once(from).chain(chain.iter().map(|file| file.step.to)).collect();
        let check = Check { versions, conflicts, params: Some(params), docs, made_at };
        project.parts.get_or_default::<Upgrades>().check = Some(check);
        Ok(())
    })
}

/// Puts what the last check worked out into the project and saves it.
fn apply(cx: &TaskContext) -> Result<()> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("PARAM_Upgrader_Status_Applying"));
    wait_for_saves(cx)?;
    let (context, files, to, has_backups) = cx.read(|project| {
        let files = project.parts.get::<ProjectModel>()?.files.clone();
        let has_backups = project.shared.get::<Settings>().project.Project_Enable_Backup_Saves;
        Ok((Context::of(project)?, files, ready(project)?.1, has_backups))
    })?;
    // The save starts from it
    if context.read_binder(&game_regulation(&files, &words)?)?.1 != to {
        return Err(other_version(&words, to));
    }
    if has_backups {
        let reason = words.get("PARAM_Upgrader_Backup_Failed");
        back_up(&files).map_err(|error| {
            let error = AppError::new(ErrorCode::Io, reason).with_details(error.to_string());
            failed(error, &words, "PARAM_Upgrader_Status_Failed", Some(reason))
        })?;
    }

    let docs = cx.edit(|project| {
        if project.is_saving() {
            return Err(AppError::conflict("The project is being saved"));
        }
        let (params, version) = ready(project)?;
        replace_regulation(project, params, version)?;
        if let Some(check) = &mut project.parts.get_or_default::<Upgrades>().check {
            check.params = None;
        }
        Ok(project.parts.get::<ParamBanks>()?.primary.docs().map(|doc| doc.id).collect::<Vec<_>>())
    })?;
    let cx = cx.uncancellable();
    ParamBanks::refresh_diffs(&cx, &docs)?;
    save(&cx, &words)?;
    tracing::info!("{}", words.get("PARAM_Upgrader_Upgraded_Primary_Bank_Params"));
    Ok(())
}

/// What the last check worked out, and for which version. Fails when the params were changed since.
fn ready(project: &Project) -> Result<(Params, u64)> {
    let check = project.parts.get::<Upgrades>().ok().and_then(|upgrades| upgrades.check.as_ref());
    let check = check.filter(|check| check.state(project) == CheckState::Ready);
    let found = check.and_then(|check| Some((check.params.clone()?, *check.versions.last()?)));
    let words = project.shared.get::<Localization>();
    found.ok_or_else(|| AppError::conflict(words.get("PARAM_Upgrader_Status_Outdated")))
}

/// Keeps the project's regulation as `regulation.bin.prev`. The save does so too, but only when it is too late to stop.
fn back_up(files: &ProjectFiles) -> Result<()> {
    let path = VfsPath::new(REGULATION)?;
    match files.project().try_read(&path)? {
        Some(data) => files.write(&path.with_suffix(".prev")?, &data, &WriteOptions::NO_COPIES),
        None => Ok(()),
    }
}

fn save(cx: &TaskContext, words: &Localization) -> Result<()> {
    let failed = |details: String| {
        let message = words.get("PARAM_Upgrader_Save_Failed");
        tracing::error!("{message}\n{details}");
        AppError::new(ErrorCode::Io, message).with_details(details)
    };
    let report = ParamEditor.save(cx, SaveScope::All).map_err(|error| failed(error.to_string()))?;
    report.warnings.iter().for_each(|warning| tracing::warn!("{warning}"));
    let errors: Vec<_> = report.failed.iter().map(|file| format!("{}: {}", file.name, file.error)).collect();
    match errors.is_empty() {
        true => Ok(()),
        false => Err(failed(errors.join("\n"))),
    }
}

fn other_version(words: &Localization, version: u64) -> AppError {
    AppError::conflict(words.format("PARAM_Upgrader_Status_Game_Version_Mismatch", &[&shown(version)]))
}

/// Logs why something didn't work, and says so to the user with a text that gets the reason. `log` is what the log says
/// instead. What was cancelled or refused isn't a failure.
pub fn failed(error: AppError, words: &Localization, key: &str, log: Option<&str>) -> AppError {
    if matches!(error.code, ErrorCode::Cancelled | ErrorCode::Conflict | ErrorCode::Refused) {
        return error;
    }
    let message = words.format(key, &[&error.message]);
    let details = error.details.as_deref().unwrap_or_default();
    tracing::error!(details, "{}\n{error}", log.unwrap_or(&message));
    AppError { message, ..error }
}
