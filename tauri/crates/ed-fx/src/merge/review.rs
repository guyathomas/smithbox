//! Per-effect controls, a field comparison, and warnings about skipped dependencies.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use sb_contract::{AppError, Result};
use sb_core::merge::{
    editor::{Control, Details},
    MergeChoice, MergeNotice,
};
use sb_fxmodel::fx_model::diff;
use sb_settings::Localization;

use super::engine::{Change, Delta};
use super::{Group, Plan};
use crate::core::{binders, GameFormat};

pub(super) fn new_id(plan: &Plan, item: u32, value: &str) -> Result<String> {
    let id = value
        .trim()
        .parse::<i32>()
        .ok()
        .filter(|&id| id >= 0)
        .ok_or_else(|| AppError::invalid("Use an effect ID from 0 through 2147483647"))?;
    for group in &plan.groups {
        let row = &group.items[0];
        if group.of.target.ctx.taken.contains(&id)
            || matches!(&row.of.change, Change::Effect(delta) if delta.id==id)
            || (row.id != item && row.of.new_id.as_ref().is_some_and(|n| n.parse().ok() == Some(id)))
        {
            return Err(AppError::conflict(format!("Effect ID {id} is already in use")));
        }
    }
    Ok(id.to_string())
}

fn fields(delta: &Delta, format: &GameFormat, details: &mut Details) {
    let [base, mine, other] =
        [&delta.base, &delta.mine, &delta.other].map(|v| v.as_ref().and_then(|v| format.read(&v.bytes, false).ok()));
    let mut rows = BTreeMap::new();
    if let Some(base) = base {
        for (i, e) in [(1, &mine), (2, &other)] {
            let Some(effect) = e else { continue };
            for d in diff(&base, effect) {
                let row = rows
                    .entry(d.key)
                    .or_insert_with(|| [d.a.clone(), mine.as_ref().and(d.a.clone()), other.as_ref().and(d.a)]);
                row[i] = d.b;
            }
        }
    } else if let (Some(a), Some(b)) = (mine, other) {
        for d in diff(&a, &b) {
            rows.insert(d.key, [None, d.a, d.b]);
        }
    }
    details.comparisons = rows.into_iter().collect();
}

pub(super) fn details(group: &Group) -> Details {
    let ctx = &group.of.target.ctx;
    let words = &ctx.words;
    let mut details = Details::default();
    let Change::Effect(delta) = &group.items[0].of.change else { return details };
    if delta.accepts_destination() {
        let mut options = vec![(String::new(), words.get("FX_Merge_Binders_Needed").to_owned())];
        options.extend(ctx.binders.iter().map(|(key, entry)| (key.clone(), entry.path.as_str().to_owned())));
        details.controls.push(Control {
            key: "binder".into(),
            label: words.get("FX_Merge_Column_Binders").to_owned(),
            value: delta.destination.clone(),
            options,
        });
    }
    if delta.chooses_removals() {
        details.controls.push(Control {
            key: "remove".into(),
            label: words.get("FX_Merge_Removals").to_owned(),
            value: delta.removals.to_string(),
            options: vec![
                ("false".into(), words.get("FX_Merge_Choice_Mine").to_owned()),
                ("true".into(), words.get("FX_Merge_Choice_Theirs").to_owned()),
            ],
        });
    }
    for (prefix, binders) in [("+", &delta.add), ("−", &delta.remove), ("?", &delta.missing)] {
        for path in binders {
            details.notices.push(MergeNotice { text: format!("{prefix} {path}"), details: String::new() });
        }
    }
    fields(delta, &ctx.format, &mut details);
    details
}

pub(super) fn option(group: &mut Group, key: &str, value: &str) -> Result<()> {
    if let Change::Effect(delta) = &mut group.items[0].of.change {
        match key {
            "binder"
                if delta.accepts_destination()
                    && (value.is_empty() || group.of.target.ctx.binders.contains_key(value)) =>
            {
                delta.destination = value.to_owned();
                return Ok(());
            }
            "remove" if delta.chooses_removals() && matches!(value, "true" | "false") => {
                delta.removals = value == "true";
                return Ok(());
            }
            _ => (),
        }
    }
    Err(AppError::invalid("Invalid FX merge option"))
}

pub(super) fn notices(plan: &Plan) -> Vec<MergeNotice> {
    let Some(group) = plan.groups.first() else { return Vec::new() };
    let words: &Localization = &group.of.target.ctx.words;
    let mut local = BTreeSet::new();
    let mut resources = HashMap::<_, Vec<_>>::new();
    let mut chosen = vec![];
    for group in &plan.groups {
        let item = &group.items[0];
        let take = group.is_included && item.choice == MergeChoice::Theirs;
        match &item.of.change {
            Change::Effect(delta) if !delta.membership && delta.other.is_some() => {
                if take {
                    chosen.push(delta);
                } else {
                    local.insert(delta.id);
                }
            }
            Change::Resource(import) if !take => {
                let r = &import.resource;
                if let Some(key) = binders::resource_key(&r.name) {
                    resources.entry(key.id).or_default().push(r);
                }
            }
            _ => (),
        }
    }
    let mut notices = vec![];
    let mut issues = Vec::new();
    for delta in chosen {
        let label = format!("f{}", delta.id);
        let mut uses = BTreeSet::new();
        for id in delta.uses.targets.intersection(&local) {
            if *id != delta.id {
                uses.insert(format!("f{id}"));
            }
        }
        for (kind, id) in &delta.uses.resources {
            for r in resources.get(id).into_iter().flatten() {
                if kind.is_none() || *kind == Some(r.kind) {
                    uses.insert(r.name.clone());
                }
            }
        }
        if !uses.is_empty() {
            issues
                .push(words.format("FX_Merge_Unmet_Line", &[&label, &uses.into_iter().collect::<Vec<_>>().join(", ")]));
        }
        if delta.accepts_destination() && delta.destination.is_empty() && delta.mine.is_none() {
            notices.push(MergeNotice {
                text: words.format("FX_Merge_Problem_No_Binder", &[&label]),
                details: String::new(),
            });
        }
    }
    if !issues.is_empty() {
        notices.insert(
            0,
            MergeNotice { text: words.format("FX_Merge_Unmet", &[&issues.len()]), details: issues.join("\n") },
        );
    }
    notices
}
