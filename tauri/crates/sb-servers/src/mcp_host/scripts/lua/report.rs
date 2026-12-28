use super::*;
use sb_contract::VanillaStatus;
use sb_project::project_model::ProjectModel;
use std::time::{Duration, Instant};

pub(super) fn check(c: &ToolCall) -> ToolResult<Checked> {
    let of = c.trimmed("file").map(|name| File::open(c, name)).transpose()?;
    let mut result = Checked::default();
    let texts = c.read(|p| {
        if let Some(file) = &of {
            current(p, file.project)?;
        }
        let bank = bank(p)?;
        let mut texts = vec![];
        for file in bank.containers() {
            let scan =
                of.as_ref().map_or_else(|| file.is_read() && p.documents().is_unsaved(file.doc), |f| f.doc == file.doc);
            if !scan {
                continue;
            }
            result.files.push(file.name.clone());
            for script in bank.scripts_of(file) {
                if let Some(text) = script.text().filter(|_| of.is_some() || script.is_unsaved()) {
                    texts.push((file.name.clone(), script.entry_name.clone(), text.clone(), script.is_incomplete));
                }
            }
        }
        Ok(texts)
    })?;
    let words = c.host().shared.get::<Localization>();
    for (file, entry, text, incomplete) in texts {
        if let Some(message) = text.save_problem(&words, incomplete) {
            result.issues.push(Issue {
                severity: crate::mcp_host::IssueSeverity::Error,
                file: Some(file),
                location: Some(entry),
                kind: "CannotSave".into(),
                message,
            });
        }
    }
    Ok(result)
}

pub(super) fn compare(c: &ToolCall) -> ToolResult<Value> {
    let open = File::required(c)?;
    let (files, path, own, version) = c.read_at(open.project, |p| {
        let file = bank(p)?.container(open.doc)?;
        let files = p.parts.get::<ProjectModel>()?.files.clone();
        Ok((files, file.path.clone(), file.is_new(), p.documents().version(open.doc)))
    })?;
    let end = Instant::now() + Duration::from_secs(15);
    let mut state = if own { VanillaStatus::Added } else { files.status(&path) };
    if state == VanillaStatus::None {
        c.progress("Comparing Lua scripts", None);
    }
    while state == VanillaStatus::None {
        if c.is_cancelled() {
            return Err(sb_contract::AppError::cancelled().into());
        }
        if Instant::now() >= end {
            return Err(ToolError::new("The files are still being compared. Try again in a moment."));
        }
        std::thread::sleep(Duration::from_millis(40));
        state = files.status(&path);
    }
    c.read_at(open.project, |p| {
        let bank = bank(p)?;
        let file = bank.container(open.doc)?;
        if version != p.documents().version(open.doc) {
            return Err(ToolError::new("The Lua scripts changed. Compare them again."));
        }
        let limit = c.limit("limit", 1000);
        let names = |matched: fn(&Script, VanillaStatus) -> bool| {
            bank.scripts_of(file)
                .filter(|s| matched(s, file.script_status(s, state)))
                .take(limit)
                .map(|s| s.entry_name.as_str())
                .collect::<Vec<_>>()
        };
        Ok(json!({
            "editor":"lua","file":file.name,"status":status(state),
            "note":"Compares the scripts as last saved; unsaved edits are listed under 'unsaved'.",
            "added":names(|_,s|s==VanillaStatus::Added),
            "modified":names(|_,s|s==VanillaStatus::Modified),
            "unsaved":names(|s,_|s.is_unsaved())
        }))
    })
}
