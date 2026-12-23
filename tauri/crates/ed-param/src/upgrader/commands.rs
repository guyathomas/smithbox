//! The upgrade in the Tools panel: check, look at the conflicts, apply.

use std::sync::Arc;

use sb_contract::{AppError, DocId, Editor, ErrorCode, Part, Project, Registry, Result, SaveScope, TaskContext};
use sb_edit::{wait_for_saves, Edit};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{ProjectFiles, VfsPath, WriteOptions};
use sb_settings::{Localization, Settings};
use serde::Serialize;
use ts_rs::TS;

use super::chain::{lost, upgrade};
use super::conflicts::{ConflictList, ConflictTree};
use super::generate::{self, Generated};
use super::history::{game_regulation, other_version, rebuild_from, History, LocalFolder, REGULATION};
use super::loader::{regulation_game, Context, Params};
use super::shown;
use crate::bank::{param_name, replace_regulation, ParamBanks, ParamEditor};

pub fn register(r: &mut Registry) {
    r.service(Arc::new(LocalFolder::default()));
    r.query("param/upgrade", |project, (): ()| state(project));
    r.task("param/upgrade/check", |cx, (): ()| run(&cx, check));
    r.task("param/upgrade/apply", |cx, (): ()| run(&cx, apply));
    r.list("param/upgrade/conflicts", Arc::new(ConflictList));
    generate::register(r);
}

/// What came of the last tasks. It is kept here, because the page that began them can be gone when they end.
#[derive(Default)]
pub struct Upgrades {
    /// The first param of the game, which has another id when the params are loaded again.
    loaded: Option<DocId>,
    pub check: Option<Check>,
    /// The version that no diff leads to, when that was the end of the check.
    pub missing: Option<u64>,
    /// Why the check or the upgrade failed. Not when only saving it did: that ends with any save that works.
    pub error: Option<AppError>,
    pub generated: Option<Result<Generated>>,
}

impl Part for Upgrades {}

impl Upgrades {
    /// `None` when it is about params from before they were loaded again.
    pub fn get(project: &Project) -> Option<&Self> {
        project.parts.get::<Self>().ok().filter(|upgrades| upgrades.loaded == loaded(project))
    }

    pub fn get_mut(project: &mut Project) -> &mut Self {
        let loaded = loaded(project);
        let upgrades = project.parts.get_or_default::<Self>();
        if upgrades.loaded != loaded {
            *upgrades = Self { loaded, ..Self::default() };
        }
        upgrades
    }
}

fn loaded(project: &Project) -> Option<DocId> {
    Some(project.parts.get::<ParamBanks>().ok()?.vanilla.docs().next()?.id)
}

/// An upgrade that was worked out.
pub struct Check {
    /// The versions it goes through, from that of the project to that of the game.
    versions: Vec<u64>,
    pub conflicts: ConflictTree,
    /// Params of the project that the game's take the place of.
    replaced: Vec<String>,
    /// Params of the project that the game doesn't have.
    removed: Vec<String>,
    /// What the project's regulation will have. `None` when it was applied.
    params: Option<Params>,
    /// The params it was made from, and the project's version at that time.
    docs: Vec<DocId>,
    made_at: u32,
}

impl Check {
    fn state(&self, project: &Project) -> CheckState {
        let is_same = |doc: &DocId| project.check_version(*doc, self.made_at).is_ok();
        let is_unsaved = || project.parts.get::<ParamBanks>().is_ok_and(|banks| banks.start_from_vanilla);
        match &self.params {
            Some(_) if self.docs.iter().all(is_same) => CheckState::Ready,
            Some(_) => CheckState::Outdated,
            None if is_unsaved() => CheckState::NotSaved,
            None => CheckState::Applied,
        }
    }
}

/// It changes with every task of `param/upgrade`, with every change of a param, and when the params are saved.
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
    /// Why the last check or upgrade failed.
    pub error: Option<AppError>,
    /// The diff that was made last.
    pub generated: Option<Generated>,
    /// Why there is none.
    pub generator_error: Option<AppError>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct UpgradeCheck {
    /// The versions it goes through, from that of the project to that of the game.
    pub versions: Vec<String>,
    pub conflicts: usize,
    /// Params of the project that the game's take the place of: they couldn't be read, or an older version didn't have them.
    pub replaced: Vec<String>,
    /// Params of the project that the game doesn't have.
    pub removed: Vec<String>,
    pub state: CheckState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "UpgradeCheckState")]
pub enum CheckState {
    Ready,
    /// The params were changed since.
    Outdated,
    /// Applied, but saving it failed.
    NotSaved,
    Applied,
}

fn state(project: &Project) -> Result<Upgrade> {
    let banks = project.parts.get::<ParamBanks>()?;
    let is_supported = regulation_game(project.parts.get::<ProjectModel>()?.descriptor.project_type).is_some();
    let (ours, newest) = (banks.primary.version(), banks.vanilla.version());
    let is_needed = is_supported && ours < newest;
    let upgrades = Upgrades::get(project);
    let check = upgrades.and_then(|upgrades| upgrades.check.as_ref()).map(|check| UpgradeCheck {
        versions: check.versions.iter().copied().map(shown).collect(),
        conflicts: check.conflicts.count(),
        replaced: check.replaced.clone(),
        removed: check.removed.clone(),
        state: check.state(project),
    });
    let generated = upgrades.and_then(|upgrades| upgrades.generated.clone());
    Ok(Upgrade {
        is_supported,
        project_version: shown(ours),
        game_version: shown(newest),
        is_needed,
        check,
        missing: upgrades.and_then(|upgrades| upgrades.missing).filter(|_| is_needed).map(shown),
        error: upgrades.and_then(|upgrades| upgrades.error.clone()),
        generator_error: generated.as_ref().and_then(|made| made.as_ref().err().cloned()),
        generated: generated.and_then(Result::ok),
    })
}

/// Runs a check or an upgrade and keeps why it failed.
fn run(cx: &TaskContext, work: impl FnOnce(&TaskContext) -> Result<()>) -> Result<()> {
    let result = work(cx);
    let error = result.clone().err().filter(|error| error.code != ErrorCode::Cancelled);
    // It only fails when the project was closed, so that nobody asks any more
    let _ = cx.uncancellable().edit(|project| {
        let is_unsaved = project.parts.get::<ParamBanks>()?.start_from_vanilla;
        Upgrades::get_mut(project).error = error.filter(|_| !is_unsaved);
        Ok(())
    });
    result
}

/// Works out the upgrade. When a step is missing that is in [`Upgrade::missing`] afterwards, and no error.
fn check(cx: &TaskContext) -> Result<()> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("PARAM_Upgrader_Status_Preparing"));
    let log = words.get("PARAM_Upgrader_Conflict_Check_Failed");
    prepare(cx, &words).map_err(|error| failed(error, &words, "PARAM_Upgrader_Status_Failed", Some(log)))
}

fn prepare(cx: &TaskContext, words: &Localization) -> Result<()> {
    let (context, files, from, ours, docs, made_at) = cx.edit(|project| {
        // Fails for the other games
        History::of(project)?;
        project.take_back()?;
        let ParamBanks { primary, vanilla, .. } = project.parts.get::<ParamBanks>()?;
        let from = primary.version();
        if from >= vanilla.version() {
            return Err(AppError::refused(words.get("PARAM_Upgrader_No_Upgrade_Needed")));
        }
        let ours: Params = primary.regulation_params().map(|(doc, param)| (doc.name.clone(), param)).collect();
        let docs: Vec<_> = primary.regulation_params().map(|(doc, _)| doc.id).collect();
        let files = project.parts.get::<ProjectModel>()?.files.clone();
        let copied = (Context::of(project)?, files, from, ours, docs, project.version());
        let upgrades = Upgrades::get_mut(project);
        (upgrades.check, upgrades.missing) = (None, None);
        Ok(copied)
    })?;
    let made = match rebuild_from(&cx.part(0.0, 0.7), from)? {
        Ok(made) => made,
        Err(missing) => {
            return cx.edit(|project| {
                Upgrades::get_mut(project).missing = Some(missing);
                Ok(())
            });
        }
    };

    let (regulation, _) = context.read_binder(&files.fs().read(&VfsPath::new(REGULATION)?)?)?;
    let names = regulation.files.iter().filter_map(|file| param_name(file.name.as_deref()?));
    let lost = lost(names, &ours, &made.versions).into_iter().map(str::to_owned);
    let (replaced, removed) = lost.partition(|name| made.game.files.contains_key(name));
    let (params, conflicts) = upgrade(ours, &made.diffs, &made.versions, &cx.part(0.7, 1.0))?;

    cx.edit(|project| {
        let conflicts = ConflictTree::new(conflicts, |count| project.ids(count));
        let versions = std::iter::once(from).chain(made.diffs.iter().map(|diff| diff.to_version)).collect();
        let params = Some(params);
        Upgrades::get_mut(project).check =
            Some(Check { versions, conflicts, replaced, removed, params, docs, made_at });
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
            return Err(AppError::conflict(words.get("PARAM_Upgrader_Error_Saving")));
        }
        let (params, version) = ready(project)?;
        replace_regulation(project, params, version)?;
        if let Some(check) = &mut Upgrades::get_mut(project).check {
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
    let check = Upgrades::get(project).and_then(|upgrades| upgrades.check.as_ref());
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
