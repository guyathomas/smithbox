use sb_contract::{AppError, Result, TaskContext};
use serde::Serialize;
use ts_rs::TS;

#[derive(Default, Serialize, TS)]
#[ts(rename = "DeveloperReport")]
pub(super) struct Report {
    // Items read or inspected, including failures.
    pub checked: usize,
    pub changed: usize,
    pub outputs: Vec<String>,
    pub clipboard: Option<String>,
    pub issues: Vec<Issue>,
}

#[derive(Serialize, TS)]
#[ts(rename = "DeveloperIssue")]
pub(super) struct Issue {
    name: String,
    detail: String,
    pub bytes: Option<(usize, usize)>,
}

impl Report {
    pub fn checking(&mut self, cx: &TaskContext, name: &str, total: usize) -> Result<()> {
        cx.check()?;
        if self.checked.is_multiple_of(16) || self.checked + 1 == total {
            cx.message(name);
            cx.progress(self.checked, total)?;
        }
        self.checked += 1;
        Ok(())
    }
    pub fn note(&mut self, name: impl Into<String>, detail: impl Into<String>) {
        self.issues.push(Issue { name: name.into(), detail: detail.into(), bytes: None });
    }

    pub fn failed(&mut self, name: impl Into<String>, error: AppError) {
        self.note(name, error.message);
    }

    pub fn compare(&mut self, name: &str, raw: &[u8], written: &[u8]) {
        if raw != written {
            self.changed += 1;
            self.issues.push(Issue {
                name: name.to_owned(),
                detail: String::new(),
                bytes: Some((raw.len(), written.len())),
            });
        }
    }
}
