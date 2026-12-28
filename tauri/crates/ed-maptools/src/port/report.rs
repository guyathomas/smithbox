//! The task event is small. Interested views can fetch a bounded tail by task
//! ID, including after a failure. The file keeps the full transcript.
use super::{
    pair::{PortPair, PortRequest, Selected},
    stage::Stage,
};
use chrono::Local;
use parking_lot::Mutex;
use sb_contract::{task::TaskArgs, AppError, ErrorCode, Part, Project, Result, TaskContext, TaskId};
use sb_edit::Edit;
use sb_project::{project_model::ProjectModel, vfs::VfsPath};
use serde::Serialize;
use std::{collections::BTreeMap, sync::Arc};
use ts_rs::TS;

const LINES: usize = 120;
const LINE_BYTES: usize = 2048;
const FINISHED: usize = 4;

#[derive(Default)]
struct Logs(BTreeMap<TaskId, Arc<Mutex<PortLog>>>);
impl Part for Logs {}

#[derive(Default, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub(super) struct PortLog {
    lines: Vec<PortLine>,
    report_path: Option<String>,
}

#[derive(Clone, Serialize, TS)]
struct PortLine {
    warning: bool,
    text: String,
}

pub(super) fn log(p: &Project, args: TaskArgs) -> Result<PortLog> {
    Ok(p.parts
        .get::<Logs>()
        .ok()
        .and_then(|logs| logs.0.get(&args.task))
        .map(|entry| entry.lock().clone())
        .unwrap_or_default())
}

#[derive(Default)]
pub(super) struct Progress {
    live: Arc<Mutex<PortLog>>,
    notes: usize,
    warnings: usize,
}

impl Logs {
    fn register(&mut self, task: TaskId, progress: &Progress) {
        self.prune();
        self.0.insert(task, progress.live.clone());
    }

    fn prune(&mut self) {
        // A conversion keeps its own strong reference. Keep the newest completed
        // logs for views still receiving the final events, including failed tasks.
        let stale: Vec<_> = self
            .0
            .iter()
            .rev()
            .filter(|(_, e)| Arc::strong_count(e) == 1)
            .skip(FINISHED)
            .map(|(&task, _)| task)
            .collect();
        for id in stale {
            self.0.remove(&id);
        }
    }
}

pub(super) fn finished(cx: &TaskContext) {
    // All active tasks may have finished together. Drop older results even
    // when the user never starts another port.
    let _ = cx.uncancellable().edit(|p| {
        p.parts.get_mut::<Logs>()?.prune();
        Ok(())
    });
}

pub(super) fn path(
    pair: PortPair,
    request: &PortRequest,
    mut exists: impl FnMut(&VfsPath) -> Result<bool>,
) -> Result<VfsPath> {
    let base = format!(
        "/.smithbox/port/{} {} to {} {}",
        pair.id,
        request.source_map,
        request.target_map,
        Local::now().format("%Y-%m-%d %H-%M")
    );
    for n in 1..=10_000 {
        let suffix = if n == 1 { String::new() } else { format!(" ({n})") };
        let candidate = VfsPath::new(&format!("{base}{suffix}.txt"))?;
        if !exists(&candidate)? {
            return Ok(candidate);
        }
    }
    Err(AppError::conflict("No free name for the port report."))
}

impl Stage {
    pub(super) fn start(&self, cx: &TaskContext) -> Result<()> {
        let id = cx.id();
        cx.edit(|p| {
            p.parts.get_or_default::<Logs>().register(id, &self.progress);
            Ok(())
        })
    }

    pub(super) fn step(&mut self, cx: &TaskContext, message: &str) {
        self.flush();
        self.notes.push(message.to_owned());
        self.flush();
        cx.message(message);
    }

    pub(super) fn flush(&mut self) {
        let progress = &mut self.progress;
        if progress.notes == self.notes.len() && progress.warnings == self.warnings.len() {
            return;
        }
        let mut log = progress.live.lock();
        for (warning, lines, offset) in
            [(false, &self.notes, &mut progress.notes), (true, &self.warnings, &mut progress.warnings)]
        {
            let start = (*offset).max(lines.len().saturating_sub(LINES));
            log.lines.extend(lines[start..].iter().map(|text| {
                let text = if text.len() > LINE_BYTES {
                    let end = text.floor_char_boundary(LINE_BYTES - '…'.len_utf8());
                    format!("{}…", &text[..end])
                } else {
                    text.clone()
                };
                PortLine { text, warning }
            }));
            *offset = lines.len();
        }
        let trim = log.lines.len().saturating_sub(LINES);
        log.lines.drain(..trim);
    }

    pub(super) fn saved(&mut self, file: &str) {
        self.flush();
        self.progress.live.lock().report_path = Some(file.to_owned());
    }

    pub(super) fn transcript(&self, stopped: Option<&AppError>) -> Vec<u8> {
        let mut lines = self.notes.clone();
        lines.push(String::new());
        lines.extend(self.warnings.iter().map(|w| format!("Warning: {w}")));
        if let Some(error) = stopped {
            let reason = if error.code == ErrorCode::Cancelled { "Cancelled" } else { "Failed" };
            lines.push(format!("{reason}: {}", error.message));
            lines.extend(error.details.iter().cloned());
        }
        let failures = usize::from(stopped.is_some_and(|e| e.code != ErrorCode::Cancelled));
        let checks = if failures == 1 { "1 failed check" } else { "0 failed checks" };
        lines.push(format!("{checks}, {} warnings\n", self.warnings.len()));
        lines.join("\n").into_bytes()
    }

    pub(super) fn failed(
        &mut self,
        cx: &TaskContext,
        selected: &Selected,
        request: &PortRequest,
        error: AppError,
    ) -> AppError {
        self.flush();
        let report = self.transcript(Some(&error));
        // Even on cancellation, the diagnostic can be written independently.
        // Never follow a project switch, a redirected export, or a concurrent save.
        let saved = cx.uncancellable().read(|p| {
            let files = &p.parts.get::<ProjectModel>()?.files;
            if p.is_saving() || files.writes_redirected() || files.root() != selected.target.files.root() {
                return Err(AppError::conflict("The target project is changing or being saved."));
            }
            let reserve = |candidate: &VfsPath| {
                files
                    .try_reserve(std::slice::from_ref(candidate))
                    .ok_or_else(|| AppError::conflict("Another editor is saving the report."))
            };
            let name = path(selected.pair, request, |candidate| {
                files.check_unlinked(candidate)?;
                reserve(candidate)?.run(|| Ok(files.project().try_read_part(candidate, 0, 0)?.is_some()))
            })?;
            reserve(&name)?.run(|| files.write_new(&name, &report))?;
            Ok(files.root().join(name.relative()).display().to_string())
        });
        match saved {
            Ok(file) => {
                self.progress.live.lock().report_path = Some(file.clone());
                error.with_details(format!("Port report: {file}"))
            }
            Err(reason) => error.with_details(format!("Could not save the port report: {reason}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_consumers_get_a_bounded_tail_and_the_report_is_complete() {
        let mut stage = Stage::default();
        for i in 0..LINES * 2 {
            stage.notes.push(format!("Piece {i}"));
            stage.flush();
        }
        stage.warnings.push("Skipped".into());
        stage.flush();
        let live = stage.progress.live.lock();
        assert_eq!(live.lines.len(), LINES);
        assert_eq!(live.lines[0].text, format!("Piece {}", LINES + 1));
        assert!(live.lines.last().unwrap().warning);
        let report = String::from_utf8(stage.transcript(Some(&AppError::cancelled()))).unwrap();
        assert!(report.starts_with("Piece 0\n"));
        assert!(report.contains("Warning: Skipped\nCancelled:"));
        drop(live);
        stage.notes.push("地".repeat(LINE_BYTES));
        stage.flush();
        let live = stage.progress.live.lock();
        assert!(live.lines.last().unwrap().text.len() <= LINE_BYTES);
        assert!(live.lines.last().unwrap().text.ends_with('…'));
        assert!(stage.transcript(None).len() > LINE_BYTES * 3);
    }

    #[test]
    fn late_progress_is_separate_from_newer_runs() {
        let mut logs = Logs::default();
        let running = Progress::default();
        logs.register(TaskId(1), &running);
        for id in 2..=21 {
            logs.register(TaskId(id), &Progress::default());
        }
        assert!(logs.0.contains_key(&TaskId(1)));
        assert!(!logs.0.contains_key(&TaskId(2)));
        assert!(logs.0.contains_key(&TaskId(21)));
        assert!(logs.0.len() <= FINISHED + 2);
    }
}
