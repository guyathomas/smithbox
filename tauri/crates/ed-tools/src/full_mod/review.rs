//! The conflict filter is shared by pagination and bulk choices.
use std::{
    io::{self, Write},
    sync::Arc,
};

use ed_param::merge::{Conflict as ParamConflict, Resolution};
use sb_contract::{AppError, Result, TaskContext};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{
    choices::{BinderSummary, Choice, Kind},
    folders::Group,
    plan::{Action, Analysis, FilePlan},
    services::Engine,
};

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "FullModFilter")]
pub(super) struct Filter {
    pub text: String,
    pub unresolved: bool,
    pub regulation: Option<bool>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "FullModQuery")]
pub(super) struct Query {
    pub id: u32,
    pub filter: Filter,
    pub first: usize,
    pub count: usize,
    pub files: bool,
}

#[derive(Debug, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "FullModScope")]
pub(super) enum Scope {
    One { group: usize, index: usize },
    Matches { filter: Filter },
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "FullModResolve")]
pub(super) struct Resolve {
    pub id: u32,
    pub scope: Scope,
    pub resolution: Resolution,
}

#[derive(Debug, Serialize, TS)]
#[ts(rename = "FullModFile")]
pub(super) struct File {
    relative: String,
    action: Action,
    paths: Vec<String>,
    binder: Option<BinderSummary>,
    notes: Vec<String>,
    conflicts: usize,
}

#[derive(Debug, Serialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "FullModRow")]
pub(super) enum Row {
    Entry { group: usize, index: usize, relative: String, earlier: String, choice: Choice },
    Regulation { group: usize, index: usize, conflict: ParamConflict, resolved: bool, superseded: bool },
}

#[derive(Debug, Serialize, TS, Default)]
#[ts(rename = "FullModSummary")]
pub(super) struct Summary {
    scanned: usize,
    ignored: usize,
    copy: usize,
    identical: usize,
    conflict: usize,
    regulation: usize,
    binder: usize,
    gparam: usize,
    esd: usize,
    emevd: usize,
    conflicts: usize,
    unresolved: usize,
    warnings: usize,
}

#[derive(Debug, Serialize, TS)]
#[ts(rename = "FullModState")]
pub(super) struct State {
    id: u32,
    suggestion: String,
    summary: Summary,
    stale: bool,
    filtered: usize,
    rows: Vec<Row>,
    files: Vec<File>,
}

// For the third and later semantic input the previous value may already combine
// several files. Whole-file conflicts always compare the first and last source.
fn earlier(group: &Group, choice: &Choice) -> String {
    if choice.problem.kind != Kind::File && group.inputs.len() > 2 {
        if let Some(n) = group.inputs.iter().position(|f| f.path == choice.problem.source).filter(|n| *n > 1) {
            let names = group.inputs[..n].iter().map(|f| f.path.as_str()).collect::<Vec<_>>().join(" + ");
            return format!("Merged earlier sources ({names})");
        }
    }
    group.inputs[0].path.clone()
}

enum Item<'a> {
    Entry(&'a Choice),
    Regulation(&'a ParamConflict, bool),
}

impl Item<'_> {
    fn resolved(&self) -> bool {
        match self {
            Self::Entry(c) => c.resolution != Resolution::Unresolved,
            Self::Regulation(c, skip) => *skip || c.valid(),
        }
    }

    fn matches(&self, filter: &Filter, text: &str, group: &Group) -> bool {
        if filter.regulation.is_some_and(|r| r != matches!(self, Self::Regulation(..)))
            || (filter.unresolved && self.resolved())
        {
            return false;
        }
        let contains = |s: &str| s.to_lowercase().contains(text);
        if text.is_empty() || contains(&group.relative) {
            return true;
        }
        match self {
            Self::Entry(c) => {
                let p = &c.problem;
                [p.path.as_str(), &p.reason, &p.existing, &p.incoming, &p.source, &earlier(group, c)]
                    .into_iter()
                    .any(contains)
                    || contains(&format!("{:?}", p.kind))
            }
            Self::Regulation(c, _) => {
                contains(&c.param)
                    || contains(&c.row_name)
                    || contains(&c.id.to_string())
                    || contains(&c.field)
                    || c.candidates.iter().any(|v| contains(&v.value) || v.sources.iter().any(|s| contains(s)))
            }
        }
    }
}

fn items(plan: &FilePlan) -> impl Iterator<Item = Item<'_>> {
    plan.choices.iter().map(Item::Entry).chain(
        plan.params.iter().flat_map(|a| a.plan.conflicts.iter().map(|c| Item::Regulation(c, a.plan.superseded(c)))),
    )
}

pub(super) fn state(analysis: &Analysis, query: &Query, stale: bool) -> State {
    let mut summary =
        Summary { scanned: analysis.folders.scanned, ignored: analysis.folders.ignored.len(), ..Summary::default() };
    let text = query.filter.text.trim().to_lowercase();
    let mut rows = Vec::new();
    let mut files = Vec::new();
    let mut filtered = 0;
    let take = query.count.min(200);
    for (group, (g, plan)) in analysis.groups().enumerate() {
        match plan.action {
            Action::Copy => summary.copy += 1,
            Action::Identical => summary.identical += 1,
            Action::Conflict => summary.conflict += 1,
            Action::Regulation => summary.regulation += 1,
            Action::Binder => summary.binder += 1,
            Action::Gparam => summary.gparam += 1,
            Action::Esd => summary.esd += 1,
            Action::Emevd => summary.emevd += 1,
        }
        summary.warnings += plan.notes.len();
        let start = summary.conflicts;
        for (index, item) in items(plan).enumerate() {
            summary.conflicts += 1;
            let resolved = item.resolved();
            summary.unresolved += usize::from(!resolved);
            if query.files || !item.matches(&query.filter, &text, g) {
                continue;
            }
            if filtered >= query.first && rows.len() < take {
                rows.push(match item {
                    Item::Entry(c) => Row::Entry {
                        group,
                        index,
                        relative: g.relative.clone(),
                        earlier: earlier(g, c),
                        choice: c.clone(),
                    },
                    Item::Regulation(c, superseded) => {
                        Row::Regulation { group, index, conflict: c.clone(), resolved, superseded }
                    }
                });
            }
            filtered += 1;
        }
        if query.files
            && (text.is_empty()
                || g.relative.to_lowercase().contains(&text)
                || plan.notes.iter().any(|n| n.to_lowercase().contains(&text))
                || format!("{:?}", plan.action).to_lowercase().contains(&text))
        {
            if filtered >= query.first && files.len() < take {
                files.push(File {
                    relative: g.relative.clone(),
                    action: plan.action,
                    paths: g.inputs.iter().map(|i| i.path.clone()).collect(),
                    binder: plan.binder,
                    notes: plan.notes.clone(),
                    conflicts: summary.conflicts - start,
                });
            }
            filtered += 1;
        }
    }
    let suggestion = std::path::Path::new(&analysis.folders.roots[0])
        .parent()
        .map(|p| p.join("Merged_Mod").display().to_string())
        .unwrap_or_default();
    State { id: query.id, suggestion, summary, stale, filtered, rows, files }
}

pub(super) fn resolve(cx: &TaskContext, analysis: &mut Analysis, args: Resolve) -> Result<()> {
    let engine = Engine::new(cx)?;
    let mut changed = false;
    for (group, (g, plan)) in analysis.folders.files.values().zip(&mut analysis.plans).enumerate() {
        cx.check()?;
        let selected = match &args.scope {
            Scope::One { group: id, index } if *id == group => vec![*index],
            Scope::One { .. } => continue,
            Scope::Matches { filter } => {
                if matches!(args.resolution, Resolution::Manual { .. } | Resolution::UseSource { .. }) {
                    return Err(AppError::invalid("Choose an order for bulk resolution"));
                }
                let text = filter.text.trim().to_lowercase();
                items(plan).enumerate().filter_map(|(i, item)| item.matches(filter, &text, g).then_some(i)).collect()
            }
        };
        if selected.is_empty() {
            continue;
        }
        changed = true;
        let plan = Arc::make_mut(plan);
        if let Some(params) = &mut plan.params {
            for index in selected {
                params.plan.choose(index, args.resolution.clone())?;
            }
        } else {
            for index in selected {
                let c = plan.choices.get_mut(index).ok_or_else(|| AppError::not_found("Missing conflict"))?;
                c.choose(args.resolution.clone())?;
            }
            if plan.action != Action::Conflict {
                *plan = plan.changed(&engine, analysis.options, g)?;
            }
        }
    }
    if !changed {
        return Err(AppError::not_found("No matching conflicts"));
    }
    Ok(())
}

pub(super) fn report(analysis: &Analysis, file: &mut impl Write) -> io::Result<()> {
    writeln!(file, "Smithbox full mod merge\n")?;
    for (n, folder) in analysis.folders.roots.iter().enumerate() {
        writeln!(file, "Mod {}  {folder}", n + 1)?;
    }
    writeln!(file, "\nOptions  {:?}", analysis.options)?;
    writeln!(file, "Scanned {} files, ignored {}\n", analysis.folders.scanned, analysis.folders.ignored.len())?;
    for (group, plan) in analysis.groups() {
        writeln!(file, "{:?}  {}", plan.action, group.relative)?;
        for source in &group.inputs {
            writeln!(file, "  {}", source.path)?;
        }
        if let Some(stats) = &plan.binder {
            writeln!(file, "  {stats:?}")?;
        }
        for note in &plan.notes {
            writeln!(file, "  {note}")?;
        }
        for item in items(plan) {
            match item {
                Item::Entry(c) => {
                    let p = &c.problem;
                    writeln!(file, "  {:?}  {}  {}  {:?}", p.kind, p.path, p.reason, c.resolution)?;
                    writeln!(file, "    {}  {:?} / {:?}", p.source, p.existing, p.incoming)?;
                }
                Item::Regulation(c, skipped) => {
                    let decision = if skipped {
                        "superseded".to_string()
                    } else if let Some(selected) = c.selected() {
                        format!("{:?}  {:?}", selected.sources, selected.value)
                    } else {
                        format!("{:?}", c.resolution)
                    };
                    writeln!(file, "  {}/{}:{}/{}  {decision}", c.param, c.id, c.index, c.field)?;
                }
            }
        }
    }
    for name in &analysis.folders.ignored {
        writeln!(file, "Ignored  {name}")?;
    }
    Ok(())
}
