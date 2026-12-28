//! Inspector rows are snapshots. They never retain model, parameter or
//! animation resources on the UI side.
use super::prepare::Prepared;
use crate::tae_data::{TimeActAssets, TimeActBanks};
use ed_preview::animation::layers::Evaluation;
use sb_contract::{AppError, Project, Result};
use sb_core::reference_helpers::ProjectEnums;
use serde::Serialize;
use ts_rs::TS;

#[derive(Serialize, TS)]
pub struct Behavior {
    source: String,
    path: String,
    layers: Vec<BehaviorLayer>,
    variables: Vec<(String, f32)>,
    modified: bool,
}

#[derive(Serialize, TS)]
struct BehaviorLayer {
    label: String,
    animation: String,
    weight: f32,
    under: bool,
    masked: bool,
    loaded: bool,
}

impl Behavior {
    pub fn of(evaluation: &Evaluation, modified: bool) -> Self {
        let plan = &evaluation.plan;
        let layers = plan
            .layers
            .iter()
            .enumerate()
            .map(|(i, l)| BehaviorLayer {
                label: l.label.to_string(),
                animation: l.animation_name.to_string(),
                weight: l.weight,
                under: l.underlay,
                masked: l.bone_weights.is_some(),
                loaded: evaluation.clip(i).is_some(),
            })
            .collect();
        Self {
            source: evaluation.source.clone(),
            path: plan.path.clone(),
            layers,
            variables: plan.variables.iter().map(|(s, v)| (s.to_string(), *v)).collect(),
            modified,
        }
    }
}

pub fn validate(current: Option<&Prepared>, name: &str, value: f32) -> Result<()> {
    let valid = current
        .and_then(|p| p.behavior.as_ref())
        .is_some_and(|b| b.plan.variables.iter().any(|(label, _)| label.as_ref() == name));
    if !valid || !value.is_finite() {
        return Err(AppError::invalid("Unknown behavior variable or invalid value"));
    }
    Ok(())
}

pub fn states(project: &Project, current: &Prepared) -> Vec<(i32, String)> {
    let Some(take) = &current.take else { return Vec::new() };
    let def = current
        .key
        .source
        .and_then(|uid| project.parts.get::<TimeActBanks>().ok()?.source(uid).ok())
        .and_then(|s| project.parts.get::<TimeActAssets>().ok()?.def(&s.name));
    let lookup = project.shared.service::<dyn ProjectEnums>();
    let mut fields = std::collections::HashMap::new();
    for event in &take.events.0 {
        if let Some(id) = event.state {
            fields.entry(id).or_insert(event.kind);
        }
    }
    take.events
        .states()
        .into_iter()
        .map(|state| {
            let name = || {
                let field = def?.field(*fields.get(&state)?, "StateInfo")?;
                let table = lookup.as_deref()?.find(project, &field.project_enum)?;
                let key = state.to_string();
                table
                    .options
                    .into_iter()
                    .find(|o| o.key == key && !o.name.is_empty())
                    .map(|o| format!("{state}: {}", o.name))
            };
            (state, name().unwrap_or_else(|| state.to_string()))
        })
        .collect()
}
