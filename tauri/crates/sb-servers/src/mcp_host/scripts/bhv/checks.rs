use super::super::super::IssueSeverity;
use super::*;
use backend::{BhvCheckContext, BhvSeverity};
use ed_havok::behavior_core::Animations;
use sb_contract::{ProjectId, TaskContext};
use sb_settings::localization::Argument;
use std::collections::{HashMap, HashSet};

pub(in super::super) fn check(c: &ToolCall, project: ProjectId) -> ToolResult<Checked> {
    let filter = c.trimmed("file");
    let names = c.read_at(project, |p| {
        Ok(bank(p)?
            .binders()
            .iter()
            .filter(|b| filter.is_none_or(|s| s.eq_ignore_ascii_case(&b.name)))
            .map(|b| b.name.clone())
            .collect::<Vec<_>>())
    })?;
    let cx = TaskContext::detached(c.host(), Some(project));
    let mut animations = HashMap::new();
    let mut skipped = Vec::new();
    for name in &names {
        if c.is_cancelled() {
            return Err(ToolError::new("The check was cancelled."));
        }
        cx.edit(|p| {
            Animations::forget(p, name);
            Ok(())
        })?;
        let ids = Animations::load(&cx, name)
            .ok()
            .map(|data| data.time_act_ids().collect::<HashSet<_>>())
            .filter(|ids| !ids.is_empty());
        if let Some(ids) = ids {
            animations.insert(name.as_str(), ids);
        } else {
            skipped.push(name.as_str());
        }
    }
    c.read_at(project, |p| {
        let words = p.shared.get::<Localization>();
        let rows = |name: &str| -> Option<HashSet<i32>> {
            let param = p.parts.get::<ed_param::bank::ParamBanks>().ok()?.primary.get(name)?;
            Some(param.param().rows().iter().map(|r| r.id).collect())
        };
        let matrix = rows("BehaviorChangeStateMatrixParam");
        let effects = rows("SpEffectParam");
        let mut notes = Vec::new();
        if matrix.is_none() || effects.is_none() {
            notes.push("param references (params not loaded)".to_owned());
        }
        if !skipped.is_empty() {
            notes.push(format!("time act animations for {}", skipped[..skipped.len().min(8)].join(", ")));
        }
        let mut out = Checked::default();
        for binder in bank(p)?.binders().iter().filter(|b| filter.is_none_or(|s| s.eq_ignore_ascii_case(&b.name))) {
            out.files.push(binder.name.clone());
            let context = BhvCheckContext {
                tae_animations: animations.get(binder.name.as_str()),
                change_state_matrix_rows: matrix.as_ref(),
                sp_effect_rows: effects.as_ref(),
            };
            for file in binder.files() {
                for issue in backend::check(file.bhv(), &context) {
                    let severity = match issue.severity {
                        BhvSeverity::Error => IssueSeverity::Error,
                        BhvSeverity::Warning => IssueSeverity::Warning,
                        BhvSeverity::Note => IssueSeverity::Note,
                    };
                    let args = issue.args.iter().map(|v| v as &dyn Argument).collect::<Vec<_>>();
                    let key = issue.problem.text_key();
                    out.issues.push(Issue {
                        severity,
                        file: Some(format!("{}/{}", binder.name, file.name())),
                        location: Some(labels::location_label(file.bhv(), issue.record, issue.place, &words)),
                        kind: key.trim_start_matches("BHV_Check_").to_owned(),
                        message: words.format(key, &args),
                    });
                }
            }
        }
        if !notes.is_empty() {
            out.issues.push(Issue {
                severity: IssueSeverity::Note,
                file: Some(filter.unwrap_or_default().to_owned()),
                location: Some(String::new()),
                kind: "Skipped".into(),
                message: format!("Not checked: {}.", notes.join("; ")),
            });
        }
        Ok(out)
    })
}
