use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_fields::Value;

use super::fields::FieldInfo;
use super::kept::KeptFields;
use super::random::RandomSource;
use super::run::QueryMatch;
use super::step::{EditStep, SkipReason};
use super::value::{shown_value, FieldKind};

/// A field that matches have, for the list of fields to edit (`MsbMassEditFieldInfo`).
#[derive(Debug, Clone, PartialEq)]
pub struct MatchedField {
    pub info: Arc<FieldInfo>,
    pub kind: FieldKind,
    /// How many of the matches have it.
    pub count: usize,
}

/// The fields of matches, in the order in which they are first met (`MsbMassEditPlanner.GetFields`).
pub fn matched_fields(matches: &[QueryMatch]) -> Vec<MatchedField> {
    let mut fields: Vec<MatchedField> = Vec::new();
    let mut by_path: HashMap<String, usize> = HashMap::new();
    for (kept, count) in alike(matches.iter().filter_map(|found| found.fields.as_ref())) {
        for info in kept.infos() {
            if let Some(field) = by_path.get(&info.path).and_then(|index| fields.get_mut(*index)) {
                field.count += count;
                continue;
            }
            by_path.insert(info.path.clone(), fields.len());
            fields.push(MatchedField { info: info.clone(), kind: FieldKind::of(&info.ty), count });
        }
    }
    fields
}

/// Counts those that have the same fields, in the order in which they are first met.
fn alike<'a>(all: impl Iterator<Item = &'a KeptFields>) -> Vec<(&'a KeptFields, usize)> {
    let mut alike: Vec<(&KeptFields, usize)> = Vec::new();
    for fields in all {
        match alike.iter_mut().find(|(first, _)| first.has_fields_of(fields)) {
            Some((_, count)) => *count += 1,
            None => alike.push((fields, 1)),
        }
    }
    alike
}

/// What an edit will do (`MsbMassEditPlan`).
#[derive(Debug, Clone, Default)]
pub struct Plan {
    /// By match, in their order.
    pub changes: Vec<PlannedChange>,
    pub skips: Vec<PlannedSkip>,
    /// How many of the matches have a change.
    pub changed: usize,
    /// How many all steps applied to, that still come out as they were.
    pub unchanged: usize,
    /// How many maps have a change.
    pub maps: usize,
}

/// What an edit makes of a field.
#[derive(Debug, Clone)]
pub struct PlannedChange {
    /// The position of the match.
    pub found: usize,
    pub field: Arc<FieldInfo>,
    pub old: Value,
    pub new: Value,
}

impl PlannedChange {
    pub fn old_text(&self) -> String {
        shown_value(&self.old)
    }

    pub fn new_text(&self) -> String {
        shown_value(&self.new)
    }
}

/// A match that an edit leaves alone.
#[derive(Debug, Clone)]
pub struct PlannedSkip {
    /// The position of the match.
    pub found: usize,
    pub reason: SkipReason,
}

/// Applies the steps in their order to the fields of each match, without changing anything (`MsbMassEditPlanner.Plan`).
/// A match is changed by all steps, or by none if one of them can't be applied to it.
///
/// The matches have to be those of a [`MassEditFilter`](super::MassEditFilter), as others don't have their fields with
/// them. Keep the plan for the edit: random numbers are drawn here, so that the user gets the values that they saw.
pub fn plan(matches: &[QueryMatch], steps: &[EditStep], random: &mut dyn RandomSource) -> Plan {
    let mut plan = Plan::default();
    let steps: Vec<_> = steps.iter().filter(|step| !step.field.trim().is_empty()).collect();
    if steps.is_empty() {
        return plan;
    }
    let mut maps = HashSet::new();
    for (found, matched) in matches.iter().enumerate() {
        let before = plan.changes.len();
        match apply_steps(matched, &steps, random) {
            Err(reason) => {
                plan.skips.push(PlannedSkip { found, reason });
                continue;
            }
            Ok(values) => {
                let changes = values.into_iter().filter(|value| *value.old != value.new);
                plan.changes.extend(changes.map(|value| PlannedChange {
                    found,
                    field: value.info.clone(),
                    old: value.old.clone(),
                    new: value.new,
                }));
            }
        }
        if plan.changes.len() > before {
            plan.changed += 1;
            maps.insert(matched.map.name.as_str());
        } else {
            plan.unchanged += 1;
        }
    }
    plan.maps = maps.len();
    plan
}

/// A field that steps were applied to.
struct Stepped<'a> {
    info: &'a Arc<FieldInfo>,
    old: &'a Value,
    new: Value,
}

/// In the order in which the steps first name a field.
fn apply_steps<'a>(
    matched: &'a QueryMatch,
    steps: &[&EditStep],
    random: &mut dyn RandomSource,
) -> Result<Vec<Stepped<'a>>, SkipReason> {
    let mut values: Vec<Stepped> = Vec::with_capacity(steps.len());
    for step in steps {
        let field = matched.fields.as_ref().and_then(|fields| fields.get(&step.field));
        let (info, old) = field.ok_or_else(|| SkipReason::no_field(&step.field))?;
        match values.iter_mut().find(|value| value.info.path == step.field) {
            Some(value) => value.new = step.apply(&info.ty, &value.new, random)?,
            None => values.push(Stepped { info, old, new: step.apply(&info.ty, old, random)? }),
        }
    }
    Ok(values)
}
