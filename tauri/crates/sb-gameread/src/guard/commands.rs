//! What the Game File Check window asks for and does (`GameReadWindow.cs`).

use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::list::ListContent;
use sb_contract::{AppError, DocId, ErrorCode, ListRow, ListSource, Project, Registry, Result, TaskContext};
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
    r.edit("game-read/drop-held", |project, decision: GameReadDecision| {
        let (files, revision) = decision.selection()?;
        let Some(guard) = guard(project) else { return Ok(GameReadSaves::default()) };
        guard.drop_held(&files, revision)?;
        guard.changed(project);
        Ok(guard.saves())
    });
    r.task("game-read/save-held", |cx, decision: GameReadDecision| save_held(&cx, decision));
    r.list("game-read/findings", Arc::new(Findings));
}

fn guard(project: &Project) -> Option<Arc<Guard>> {
    project.parts.get::<GuardPart>().ok().map(|part| part.0.clone())
}

/// Include the held revision displayed by the window. Older callers send just paths.
#[derive(Deserialize, TS)]
#[serde(untagged)]
enum GameReadDecision {
    Reviewed { files: Vec<String>, review: u32 },
    Paths(Vec<String>),
}

impl GameReadDecision {
    fn selection(self) -> Result<(HashSet<VfsPath>, Option<u32>)> {
        let (files, revision) = match self {
            Self::Reviewed { files, review } => (files, Some(review)),
            Self::Paths(files) => (files, None),
        };
        Ok((files.iter().map(|file| VfsPath::new(file)).collect::<Result<_>>()?, revision))
    }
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
    /// Revision of the exact held saves, including any replacement at the same path.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub review: Option<u32>,
    /// Additional files in the same independent transactions.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub companions: Option<Vec<String>>,
    /// Approving these files requires repeating the originating tool action.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub retry: Option<Vec<String>>,
    /// Approved for a single recheck by their originating tools.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub approved: Option<Vec<String>>,
    /// Not null when a save found something new that the user should see. The page then shows its window and gives the number to
    /// `game-read/noticed`.
    pub attention: Option<u32>,
}

impl Guard {
    fn saves(&self) -> GameReadSaves {
        let state = self.state.lock();
        let mut held = Vec::new();
        let mut companions = Vec::new();
        let mut retry = Vec::new();
        for save in state.sorted() {
            let Some(pending) = &save.held else { continue };
            held.push(save.path.relative().to_owned());
            if pending.review.is_some() {
                companions.extend(pending.files.iter().skip(1).map(|(path, _)| path.relative().to_owned()));
            } else {
                retry.push(save.path.relative().to_owned());
            }
        }
        let mut approved: Vec<_> = state
            .retry
            .iter()
            .filter(|(_, held)| held.review.is_none())
            .map(|(path, _)| path.relative().to_owned())
            .collect();
        approved.sort();
        GameReadSaves {
            version: state.version,
            docs: vec![self.doc],
            is_checked: true,
            count: state.saves.len(),
            review: (!held.is_empty()).then_some(state.revision),
            held,
            companions: (!companions.is_empty()).then_some(companions),
            retry: (!retry.is_empty()).then_some(retry),
            approved: (!approved.is_empty()).then_some(approved),
            attention: Some(state.attention).filter(|attention| *attention > state.noticed),
        }
    }
}

/// Retry independent saves with their original destinations. Conditional writes
/// receive one approval for a matching run of the complete operation.
fn save_held(cx: &TaskContext, decision: GameReadDecision) -> Result<GameReadSaves> {
    let (files, revision) = decision.selection()?;
    let localization = cx.shared().get::<Localization>();
    let Some(guard) = cx.read(|project| Ok(guard(project)))? else { return Ok(GameReadSaves::default()) };
    let selected = guard.selected(&files, revision)?;
    cx.title(localization.get("UNSAVED_Saving"));
    // The documents stay unsaved: they may have changed since
    let report = save(cx, |_| {
        let files = selected.into_iter().map(|(path, held)| {
            let guard = guard.clone();
            let paths = held.files.iter().map(|(path, _)| path.clone()).collect();
            PendingFile::new(path.relative().to_owned(), Vec::new(), paths, move |files| {
                if !guard.approve(&path, &held) {
                    return if revision.is_some() { Err(super::review_again()) } else { Ok(()) };
                }
                let Some(review) = &held.review else { return Ok(()) };
                let given: Vec<_> = held.files.iter().map(|(path, data)| (path, data.as_ref())).collect();
                let written = files.write_reviewed(review.clone(), &given);
                if written.is_err() {
                    guard.hold_again(&path, &held);
                } else {
                    guard.state.lock().allowed.insert(path);
                }
                written.map_err(|error| match error.code {
                    ErrorCode::Conflict => AppError::conflict(format!(
                        "The destination for {} or a related file changed. Review the project files and save again from the editor.",
                        given[0].0
                    )).with_details(error.to_string()),
                    _ => error,
                })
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
    if let Some(failed) = report?.failed.into_iter().find(|failed| failed.error.code == ErrorCode::Conflict) {
        return Err(failed.error);
    }
    Ok(saves)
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
