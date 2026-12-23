//! What the Game File Check window asks for and does (`GameReadWindow.cs`).

use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::list::ListContent;
use sb_contract::{DocId, ListRow, ListSource, Project, Registry, Result, TaskContext};
use sb_edit::{save, PendingFile};
use sb_project::vfs::VfsPath;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::{Finding, Guard, GuardPart, Save};
use crate::{GameReadReport, GameReadSeverity};

pub fn register(r: &mut Registry) {
    r.query("game-read/saves", |project, (): ()| Ok(guard(project).map(|guard| guard.saves()).unwrap_or_default()));
    r.edit("game-read/noticed", |project, attention: u32| {
        if let Some(guard) = guard(project) {
            let mut state = guard.state.lock();
            state.noticed = state.noticed.max(attention.min(state.attention));
        }
        Ok(())
    });
    // Both take the files that the user was shown. One that was held since then stays held
    r.edit("game-read/drop-held", |project, files: Vec<String>| {
        let files = paths(&files)?;
        let Some(guard) = guard(project) else { return Ok(GameReadSaves::default()) };
        guard.drop_held(&files);
        guard.changed(project);
        Ok(guard.saves())
    });
    r.task("game-read/save-held", |cx, files: Vec<String>| save_held(&cx, &files));
    r.list("game-read/findings", Arc::new(Findings));
}

fn guard(project: &Project) -> Option<Arc<Guard>> {
    project.parts.get::<GuardPart>().ok().map(|part| part.0.clone())
}

fn paths(files: &[String]) -> Result<HashSet<VfsPath>> {
    files.iter().map(|file| VfsPath::new(file)).collect()
}

/// What the last save of each file found. The findings are the list `game-read/findings`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GameReadSaves {
    pub version: u32,
    pub docs: Vec<DocId>,
    /// False for a game whose reading rules aren't known.
    pub is_checked: bool,
    /// The files with findings.
    pub count: usize,
    /// Those of them that weren't written.
    pub held: Vec<String>,
    /// Not null when a save found something new that the user should see. The page then shows its window and gives the number to
    /// `game-read/noticed`.
    pub attention: Option<u32>,
}

impl Guard {
    fn saves(&self) -> GameReadSaves {
        let state = self.state.lock();
        let held = state.sorted().into_iter().filter(|save| save.is_held());
        GameReadSaves {
            version: state.version,
            docs: vec![self.doc],
            is_checked: true,
            count: state.saves.len(),
            held: held.map(|save| save.path.relative().to_owned()).collect(),
            attention: Some(state.attention).filter(|attention| *attention > state.noticed),
        }
    }
}

/// Writes these files as they were when the save was stopped. One that can't be written is held again.
fn save_held(cx: &TaskContext, files: &[String]) -> Result<GameReadSaves> {
    let files = paths(files)?;
    let localization = cx.shared().get::<Localization>();
    let Some(guard) = cx.read(|project| Ok(guard(project)))? else { return Ok(GameReadSaves::default()) };
    cx.title(localization.get("UNSAVED_Saving"));
    // The documents stay unsaved: they may have changed since
    let report = save(cx, |_| {
        let files = guard.allow_held(&files).into_iter().map(|held| {
            let guard = guard.clone();
            let name = held.first().map(|(path, _)| path.relative().to_owned()).unwrap_or_default();
            let paths = held.iter().map(|(path, _)| path.clone()).collect();
            PendingFile::new(name, Vec::new(), paths, move |files| {
                // The check runs again, and lists the file as written
                let written = match &held[..] {
                    [(header, header_bytes), (data, data_bytes)] => {
                        files.write_pair((header, header_bytes), (data, data_bytes))
                    }
                    held => held.iter().try_for_each(|(path, data)| files.write(path, data)),
                };
                written.inspect_err(|_| guard.hold_again(&held))
            })
        });
        Ok(files.collect())
    });
    for failed in report.iter().flat_map(|report| &report.failed) {
        let message = localization.format("PROJECT_GameRead_Log_Save_Failed", &[&failed.name]);
        let details = failed.error.details.as_deref().unwrap_or_default();
        tracing::error!(priority = "high", details, "{message}\n{}", failed.error);
    }
    // A cancel comes too late when the files are written, and the page still has to hear of those that are held again
    let saves = cx.uncancellable().read(|project| {
        guard.changed(project);
        Ok(guard.saves())
    })?;
    report.map(|_| saves)
}

/// The findings of all files. The cells of a row are the file, the problem, its severity as in [`GameReadSeverity`], and the
/// tooltips of the first two.
struct Findings;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FindingsArgs {
    show_notes: bool,
}

impl ListSource for Findings {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args = FindingsArgs::deserialize(args)?;
        let Some(guard) = guard(project) else { return Ok(ListContent::default()) };
        let mut state = guard.state.lock();
        for save in state.saves.values_mut().filter(|save| save.first_id.is_none()) {
            save.first_id = Some(project.ids(u32::try_from(save.findings.len()).unwrap_or(u32::MAX)).start);
        }
        let findings =
            state.sorted().into_iter().flat_map(|save| (save.first_id.unwrap_or_default()..).zip(&save.findings));
        let rows = findings.filter(|(_, finding)| args.show_notes || !finding.is_note()).map(|(id, _)| id);
        Ok(ListContent { rows: rows.collect(), docs: vec![guard.doc] })
    }

    fn rows(&self, project: &Project, _: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let Some(guard) = guard(project) else { return Ok(ids.iter().copied().map(ListRow::gone).collect()) };
        let localization = project.shared.get::<Localization>();
        let state = guard.state.lock();
        let find = |id: u32| {
            state.saves.values().find_map(|save| {
                let finding = save.findings.get(id.checked_sub(save.first_id?)? as usize)?;
                Some(row(id, save, finding, &localization))
            })
        };
        Ok(ids.iter().map(|id| find(*id).unwrap_or_else(|| ListRow::gone(*id))).collect())
    }
}

fn row(id: u32, save: &Save, finding: &Finding, localization: &Localization) -> ListRow {
    let path = save.path.relative();
    let (file, whole) = match finding.file.as_str() {
        "" => (path, path.to_owned()),
        file => (file, format!("{path} > {file}")),
    };
    let (message, rule, most) = (&finding.issue.message, finding.issue.rule, GameReadReport::MAX_PER_RULE);
    let explained = if finding.count > most {
        localization.format("PROJECT_GameRead_Problem_More_TT", &[message, &rule, &finding.count, &most])
    } else {
        localization.format("PROJECT_GameRead_Problem_TT", &[message, &rule])
    };
    let severity = match finding.issue.severity {
        GameReadSeverity::Fatal => "Fatal",
        GameReadSeverity::Wrong => "Wrong",
        GameReadSeverity::Notice => "Notice",
    };
    ListRow::new(id, vec![file.to_owned(), message.clone(), severity.to_owned(), whole, explained])
}
