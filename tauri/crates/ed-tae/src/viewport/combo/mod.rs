//! A combo belongs to one view and one source. The steps refer to full
//! animation IDs so that undoing a deletion also repairs the combo.
mod bake;
mod clip;
#[cfg(test)]
mod parity;
mod playing;
mod timing;

use super::{Open, Scene};
use crate::{
    playback::Events,
    tae_data::{TimeActAssets, TimeActBanks, TimeActSource, EDITOR},
    tae_edit::{TimeActView, TimeActViews},
};
pub(super) use playing::Running;
use sb_contract::{AppError, Project, Registry, Result};
use sb_project::project_model::ProjectModel;
use sb_render::editor;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::Arc};
pub(super) use timing::ComboCut;
use timing::{Cut, Step};
use ts_rs::TS;

pub(super) fn register(r: &mut Registry) {
    r.query("tae/combo/page", page);
    r.edit("tae/combo/add", add);
    r.edit("tae/combo/edit", edit);
    r.edit("tae/combo/start", playing::start);
    r.edit("tae/combo/stop", playing::stop);
    r.edit("tae/combo/advance", playing::advance);
    r.query("tae/combo/name", bake::name);
    r.task("tae/combo/bake", bake::bake);
}

#[derive(Debug, Clone)]
pub(crate) struct Plans {
    steps: HashMap<u32, Vec<Step>>,
    looping: bool,
    early: bool,
    revision: u32,
}

impl Default for Plans {
    fn default() -> Self {
        Self { steps: HashMap::new(), looping: false, early: true, revision: 0 }
    }
}
impl Plans {
    fn steps(&self, source: u32) -> &[Step] {
        self.steps.get(&source).map_or(&[], |s| s)
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, TS)]
struct ComboId {
    view: u32,
    source: u32,
    revision: u32,
}
impl ComboId {
    fn get(self, p: &Project) -> Result<(&TimeActView, &TimeActSource)> {
        let view = p.parts.get::<TimeActViews>()?.get(self.view)?;
        if view.source() != Some(self.source) || view.combos.revision != self.revision {
            return Err(changed());
        }
        Ok((view, p.parts.get::<TimeActBanks>()?.source(self.source)?))
    }
}
fn changed() -> AppError {
    AppError::conflict("The combo or selected source changed")
}
fn scene(p: &Project, view: u32) -> Result<Arc<Scene>> {
    editor::state(p, editor::lookup(p, EDITOR, view)?)
}

#[derive(Serialize, TS)]
struct ComboPage {
    id: ComboId,
    selected: Option<u32>,
    steps: Vec<ComboStep>,
    early: bool,
    looping: bool,
    target: Option<(String, String)>,
}

#[derive(Serialize, TS)]
struct ComboStep {
    animation: Option<u32>,
    name: String,
    alias: String,
    start: i32,
    end: i32,
    cancel: i32,
    cut: Cut,
    choices: Vec<(i32, String)>,
}

fn page(p: &Project, args: Open) -> Result<Option<ComboPage>> {
    let slot = p.parts.get::<TimeActViews>()?.get(args.view)?;
    let Some(source) = slot.source() else { return Ok(None) };
    let plan = &slot.combos;
    let id = ComboId { view: args.view, source, revision: plan.revision };
    let source = p.parts.get::<TimeActBanks>()?.source(source)?;
    let aliases = &p.parts.get::<ProjectModel>()?.aliases;
    let def = p.parts.get::<TimeActAssets>().ok().and_then(|a| a.def(&source.name)).map(Arc::as_ref);
    let include = p.shared.get::<Settings>().time_act_editor.TimeActEditor_Sim_State_Info;
    let disabled = scene(p, args.view).ok().filter(|_| include).map(|s| s.state.lock().clock.disabled.clone());
    let steps = plan.steps(source.uid);
    let target = steps.first().and_then(|step| {
        let (entry, _) = source.find_animation(step.animation)?;
        let n = entry.time_act.as_ref()?.animations.iter().map(|a| a.data.id).max()?.checked_add(1)?;
        Some((entry.file.name.clone(), n.to_string()))
    });
    let steps = steps
        .iter()
        .map(|step| {
            let name = source.rules.animation_name(step.animation);
            let mut row = ComboStep {
                animation: None,
                alias: aliases.animation(Some(&source.name), &name).unwrap_or_default().to_owned(),
                name,
                start: step.start,
                end: step.end,
                cancel: step.cancel,
                cut: Cut::default(),
                choices: vec![],
            };
            if let Some((entry, animation)) = source.find_animation(step.animation) {
                let events = Events::read(animation, def, entry.big_endian());
                row.animation = Some(animation.uid);
                row.cut = step.cut(&events, disabled.as_ref());
                row.choices = timing::choices(&events, def);
            }
            row
        })
        .collect();
    Ok(Some(ComboPage { id, selected: slot.animation(), steps, early: plan.early, looping: plan.looping, target }))
}

#[derive(Deserialize, TS)]
struct ComboAdd {
    view: u32,
    animation: u32,
}
fn add(p: &mut Project, args: ComboAdd) -> Result<()> {
    let (source, entry, animation) = p.parts.get::<TimeActBanks>()?.find_animation(args.animation)?;
    if p.parts.get::<TimeActViews>()?.get(args.view)?.source() != Some(source.uid) {
        return Err(changed());
    }
    let (uid, step) = (source.uid, Step::new(entry.full_id(source.rules, animation)));
    let next = p.new_id();
    let plan = &mut TimeActViews::view_mut(p, args.view)?.combos;
    plan.steps.entry(uid).or_default().push(step);
    plan.revision = next;
    TimeActViews::playback_changed(p, args.view);
    Ok(())
}

#[derive(Deserialize, TS)]
struct ComboEdit {
    id: ComboId,
    action: ComboAction,
}

#[derive(Deserialize, TS)]
#[serde(tag = "kind")]
enum ComboAction {
    Up { index: usize },
    Down { index: usize },
    Remove { index: usize },
    Clear,
    Set { index: usize, start: i32, end: i32, cancel: i32 },
    Early { enabled: bool },
    Loop { enabled: bool },
}

fn edit(p: &mut Project, args: ComboEdit) -> Result<()> {
    let id = args.id;
    id.get(p)?;
    let scene = scene(p, id.view).ok();
    let mut state = scene.as_ref().map(|s| s.state.lock());
    let running = state.as_mut().and_then(|s| s.combo.as_mut()).filter(|r| r.source == id.source);
    if running.is_some()
        && !matches!(args.action, ComboAction::Set { .. } | ComboAction::Early { .. } | ComboAction::Loop { .. })
    {
        return Err(AppError::refused("Stop the combo before changing its order"));
    }
    let next = p.new_id();
    let plan = &mut TimeActViews::view_mut(p, id.view)?.combos;
    let steps = plan.steps.entry(id.source).or_default();
    match args.action {
        ComboAction::Loop { enabled } => plan.looping = enabled,
        ComboAction::Early { enabled } => plan.early = enabled,
        ComboAction::Clear => steps.clear(),
        ComboAction::Set { index, start, end, cancel } => {
            let step = steps.get_mut(index).ok_or_else(changed)?;
            step.start = start.max(0);
            step.end = end.max(-1);
            step.cancel = cancel.max(-1);
        }
        ComboAction::Up { index } if index > 0 && index < steps.len() => steps.swap(index, index - 1),
        ComboAction::Down { index } if index < steps.len().saturating_sub(1) => steps.swap(index, index + 1),
        ComboAction::Remove { index } if index < steps.len() => {
            steps.remove(index);
        }
        _ => return Err(changed()),
    }
    plan.revision = next;
    if let Some(running) = running {
        running.step = steps[running.index].clone();
        running.early = plan.early;
    }
    drop(state);
    TimeActViews::playback_changed(p, id.view);
    Ok(())
}
