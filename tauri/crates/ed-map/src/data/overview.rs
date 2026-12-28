use std::collections::{BTreeMap, BTreeSet, HashMap};

use sb_contract::{DocId, Project, Result, VanillaStatus};
use sb_maps::read::entity_id;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::check_search::{check_maps, removed_entries, vanilla_status, Problem, ProblemKind, Severity};
use crate::entities::Places;
use crate::placement_rules::variations::{lot_counts, small_base_id, Appearance, RandomAppear};
use crate::session::{EntityKind, OpenMap};

#[derive(Debug, Deserialize, TS)]
pub(super) struct OverviewOf {
    view: u32,
    map: DocId,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub(super) struct Overview {
    issues: Vec<Problem>,
    errors: u32,
    warnings: u32,
    unique_ids: u32,
    minimum: Option<String>,
    maximum: Option<String>,
    gaps: Vec<(String, String)>,
    most_used: Vec<ModelUse>,
    unused: Vec<ModelUse>,
    changes: Vec<Changed>,
    removed: u32,
    placed: u32,
    always: u32,
    variations: Vec<DataVariation>,
    random_rows: Vec<DataRandomRow>,
}

#[derive(Debug, Serialize, TS)]
struct DataVariation {
    variation: i32,
    parts: u32,
    lots: Option<u32>,
}

#[derive(Debug, Serialize, TS)]
struct DataRandomRow {
    row: i32,
    parts: u32,
    slots: Option<u32>,
}

#[derive(Debug, Serialize, TS)]
struct Changed {
    object: u32,
    name: String,
    status: VanillaStatus,
}

#[derive(Debug, Serialize, TS)]
struct ModelUse {
    object: u32,
    name: String,
    count: u32,
}

pub(super) fn model_uses(map: &OpenMap) -> HashMap<String, u32> {
    let mut counts = HashMap::new();
    for (id, _) in map.of_kind(EntityKind::Part) {
        if let Ok(value) = map.value(id, "ModelName") {
            if let Some(name) = value.as_str().filter(|s| !s.is_empty()) {
                *counts.entry(name.to_owned()).or_default() += 1
            }
        }
    }
    counts
}

/// The save check reports a duplicate ID on each subsequent object. The table needs the warning on
/// both sides, so it also shows the first object and names a later one.
pub(super) fn issues(project: &Project, map: &OpenMap) -> Result<Vec<Problem>> {
    let mut issues = check_maps(project, Some(&[map.name().to_owned()]))?;
    let mut duplicates = HashMap::new();
    let mut reported = std::collections::HashSet::new();
    for issue in &issues {
        if issue.kind == ProblemKind::DuplicateEntityID {
            if let Some(id) = map.fields(issue.object).and_then(entity_id) {
                duplicates.entry(id).or_insert(issue.object);
                reported.insert(issue.object);
            }
        }
    }
    if !duplicates.is_empty() {
        let words = project.shared.get::<Localization>();
        let places = Places::of(project, map);
        for (object, _, entry) in map.entries() {
            if reported.contains(&object) {
                continue;
            }
            let Some(id) = entity_id(entry) else { continue };
            let Some(&other) = duplicates.get(&id) else { continue };
            let message = words.format("MAP_SaveCheck_Issue_Duplicate_Entity_ID", &[&id, &places.shown_name(other)]);
            issues.push(Problem {
                map: map.name().to_owned(),
                object,
                kind: ProblemKind::DuplicateEntityID,
                severity: Severity::Warning,
                path: None,
                message,
            });
        }
    }
    Ok(issues)
}

pub(super) fn overview(project: &Project, args: OverviewOf) -> Result<Overview> {
    let map = super::of_view(project, args.view, args.map)?;
    let issues = issues(project, map)?;
    let errors = issues.iter().filter(|p| p.severity == Severity::Error).count() as u32;
    let warnings = issues.len() as u32 - errors;
    let mut ids = BTreeSet::new();
    let mut changes = Vec::new();
    let mut placed = 0;
    let mut always = 0;
    let mut variations = BTreeMap::new();
    let mut random_rows = BTreeMap::new();
    for (id, kind, entry) in map.entries() {
        if !matches!(kind, EntityKind::Part | EntityKind::Region | EntityKind::Event) {
            continue;
        }
        if let Some(id) = entity_id(entry).filter(|id| *id > 0) {
            ids.insert(id);
        }
        if let Some(rule) = (kind == EntityKind::Part).then(|| Appearance::of(entry)).flatten() {
            placed += 1;
            if rule.variation < 0 {
                always += 1
            }
            for variant in rule.variations(map.name()) {
                *variations.entry(variant).or_default() += 1;
            }
            if rule.random_appear != 0 {
                *random_rows.entry(rule.random_appear).or_default() += 1;
            }
        }
        let status = vanilla_status(project, map, id);
        if matches!(status, VanillaStatus::Modified | VanillaStatus::Added) {
            changes.push(Changed { object: id, name: map.name_of(id).into_owned(), status });
        }
    }
    let mut gaps: Vec<_> =
        ids.iter().zip(ids.iter().skip(1)).filter(|(a, b)| **b - **a > 1).map(|(a, b)| (a + 1, b - 1)).collect();
    gaps.sort_by_key(|(a, b)| std::cmp::Reverse(b - a));
    let gaps = gaps.into_iter().take(5).map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let uses = model_uses(map);
    let (mut most_used, unused): (Vec<_>, Vec<_>) = map
        .models()
        .iter()
        .map(|&object| {
            let name = map.name_of(object).into_owned();
            let count = uses.get(&name).copied().unwrap_or_default();
            ModelUse { object, name, count }
        })
        .partition(|m| m.count > 0);
    most_used.sort_by_key(|m| std::cmp::Reverse(m.count));
    most_used.truncate(10);
    let removed = removed_entries(project, map.id())?.len() as u32;
    // A small base can be picked in a variation with no dedicated objects. In that session only
    // the objects shared by every variation appear. Distinguish a zero count from a missing table.
    let lots = small_base_id(map.name()).filter(|_| placed != 0).and_then(|base| {
        let counts: BTreeMap<_, _> = lot_counts(project)?
            .into_iter()
            .filter_map(|((id, variation), count)| (id == base).then_some((variation, count as u32)))
            .collect();
        (!counts.is_empty()).then_some(counts)
    });
    for id in lots.iter().flat_map(|counts| counts.keys()) {
        variations.entry(*id).or_default();
    }
    let variations = variations
        .into_iter()
        .map(|(variation, parts)| DataVariation {
            variation,
            parts,
            lots: lots.as_ref().map(|counts| counts.get(&variation).copied().unwrap_or_default()),
        })
        .collect();
    let random = (!random_rows.is_empty()).then(|| RandomAppear::of(project)).flatten();
    let random_rows = random_rows
        .into_iter()
        .map(|(row, parts)| DataRandomRow { row, parts, slots: random.as_ref().and_then(|table| table.count(row)) })
        .collect();
    Ok(Overview {
        issues,
        errors,
        warnings,
        unique_ids: ids.len() as u32,
        minimum: ids.first().map(i64::to_string),
        maximum: ids.last().map(i64::to_string),
        gaps,
        most_used,
        unused,
        changes,
        removed,
        placed,
        always,
        variations,
        random_rows,
    })
}
