//! What a mass edit will do, worked out before anything changes. The page lists it, and it is what is applied, so the two
//! can't differ. It is made from copies, outside of the project's lock.

use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::{AppError, Project, Result};
use sb_project::vfs::Text;
use sb_scripts::tae::{self, EventTemplate, ParamValue};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::steps::{parse_value, shown_value, Step};
use super::{fields, CreateEvents};
use crate::tae_data::{Animation, SourceKind, TimeAct, TimeActAssets, TimeActBanks, TimeActDef};
use crate::tae_edit::actions::{AnimationField, AnimationValue};
use crate::tae_edit::finds::{locate_all, Find, FoundMatch, FoundTimeAct};
use crate::tae_edit::numbers::{parse_number, time_text, FRAME_DURATION};
use crate::tae_edit::query::Reader;
use crate::tae_edit::{event_label, same_value, words, TimeActViews};

/// Where new events go.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Placement {
    /// One in each animation among the matches, at the times that were given.
    #[default]
    InEachAnimation,
    /// One for each event that was found, at its times moved by those that were given.
    AlongsideEachEvent,
}

/// What a mass edit will do.
#[derive(Debug, Clone)]
pub struct MassEditPlan {
    /// The changes, new events or copies.
    pub rows: Vec<PlanRow>,
    pub skips: Vec<Skip>,
    /// The matches that have the new values already.
    pub unchanged: usize,
    /// The animations that change.
    pub animations: usize,
    pub(super) work: Work,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanRow {
    /// The match it is for, by its place in the list.
    pub found: usize,
    pub text: String,
}

/// A match that nothing is done to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skip {
    pub found: usize,
    /// What it is called.
    pub text: String,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub(super) enum Work {
    Events(Vec<PlannedEvent>),
    Animations(Vec<PlannedAnimation>),
    Create {
        events: Vec<(usize, tae::Event)>,
        placement: Placement,
        skips_existing: bool,
    },
    /// The new IDs.
    Copies {
        copies: Vec<(usize, i64)>,
        takes_next_free: bool,
    },
}

/// With the values it had, to tell whether it was changed since.
#[derive(Debug, Clone)]
pub(super) struct PlannedEvent {
    pub found: usize,
    pub old: (f32, f32),
    pub new: (f32, f32),
    /// By key, with the old and the new value.
    pub parameters: Vec<(String, ParamValue, ParamValue)>,
}

#[derive(Debug, Clone)]
pub(super) struct PlannedAnimation {
    pub found: usize,
    pub values: Vec<(AnimationField, AnimationValue, AnimationValue)>,
}

impl MassEditPlan {
    /// How many events or animations are changed or added.
    pub fn count(&self) -> usize {
        match &self.work {
            Work::Events(events) => events.len(),
            Work::Animations(animations) => animations.len(),
            Work::Create { events, .. } => events.len(),
            Work::Copies { copies, .. } => copies.len(),
        }
    }

    fn new(work: Work) -> Self {
        Self { rows: Vec::new(), skips: Vec::new(), unchanged: 0, animations: 0, work }
    }
}

/// A match as it is now. One that is gone, or whose source isn't open, is as it was found.
struct Target {
    found: Arc<FoundMatch>,
    def: Option<Arc<TimeActDef>>,
    animation: Arc<Animation>,
    event: Option<usize>,
    /// The animation as it is now when only the event is gone, for what is added to each animation.
    without_event: Option<Arc<Animation>>,
}

impl Target {
    fn event(&self) -> Option<&tae::Event> {
        Some(&self.animation.events.get(self.event?)?.data)
    }

    fn time_act(&self) -> &Arc<FoundTimeAct> {
        &self.found.time_act
    }

    /// `c0000  a000  a000_003000`
    fn animation_name(&self) -> String {
        format!("{}{}", self.time_act().prefix(), self.time_act().animation_name(self.animation.data.id))
    }

    /// With the event, if it is one.
    fn name(&self) -> String {
        let name = self.animation_name();
        match self.event() {
            Some(event) => format!("{name}  {}", event_label(self.def.as_deref(), event.event_type)),
            None => name,
        }
    }
}

/// Makes the plans.
pub(super) struct Planner {
    targets: Vec<Target>,
    /// The IDs that the time acts have now, if their source is open.
    ids: Vec<(Arc<FoundTimeAct>, HashSet<i64>)>,
    reader: Reader,
    /// The layouts to pick from.
    picked: Option<Arc<TimeActDef>>,
}

impl Planner {
    pub fn new(project: &Project, view: u32, find: &Find) -> Result<Self> {
        let banks = project.parts.get::<TimeActBanks>()?;
        let assets = project.parts.get::<TimeActAssets>()?;
        let located = locate_all(banks, find.matches.iter().map(|found| &**found));
        let mut ids: Vec<(Arc<FoundTimeAct>, HashSet<i64>)> = Vec::new();
        let targets = find.matches.iter().zip(located).map(|(found, located)| {
            let (animation, event) = match located {
                Some(now) => (now.animation, now.event.and_then(|event| now.animation.event_index(event.uid))),
                None => (&found.animation, found.event),
            };
            let without_event = match located {
                Some(_) => None,
                None => found.locate_animation(banks).map(|now| now.animation.clone()),
            };
            if ids.last().is_none_or(|(last, _)| !Arc::ptr_eq(last, &found.time_act)) {
                let now = found.time_act.locate(banks).and_then(|(_, entry)| Some(ids_of(entry.time_act.as_ref()?)));
                let ids_then = || found.time_act.animation_ids.iter().copied().collect();
                ids.push((found.time_act.clone(), now.unwrap_or_else(ids_then)));
            }
            let def = assets.def(&found.time_act.source_name).cloned();
            Target { found: found.clone(), def, animation: animation.clone(), event, without_event }
        });
        let targets = targets.collect();
        Ok(Self { targets, ids, reader: Reader::new(project)?, picked: picker_def(project, view)?.cloned() })
    }

    fn text(&self) -> &Text {
        &self.reader.text
    }

    fn skip(&self, key: &str) -> String {
        (self.text())(key, &[])
    }

    /// Changes the events or animations. Each takes all steps or none, so that it is never left half edited.
    pub fn edit(&self, steps: &[Step], check: &dyn Fn() -> Result<()>) -> Result<MassEditPlan> {
        let steps: Vec<_> = steps.iter().filter(|step| !step.field.trim().is_empty()).collect();
        let mut plan = MassEditPlan::new(Work::Events(Vec::new()));
        if steps.is_empty() {
            return Ok(plan);
        }
        let (mut events, mut animations) = (Vec::new(), Vec::new());
        let mut last: Option<&Target> = None;
        for (found, target) in self.targets.iter().enumerate() {
            check()?;
            let before = plan.rows.len();
            let planned = match target.event {
                Some(_) => self.event(found, target, &steps, &mut plan.rows).map(|event| events.extend(event)),
                None => {
                    self.animation(found, target, &steps, &mut plan.rows).map(|animation| animations.extend(animation))
                }
            };
            match planned {
                Err(reason) => plan.skips.push(Skip { found, text: target.name(), reason }),
                Ok(()) if plan.rows.len() == before => plan.unchanged += 1,
                Ok(()) => {
                    let is_same = last.is_some_and(|last| Arc::ptr_eq(&last.found.animation, &target.found.animation));
                    plan.animations += usize::from(!is_same);
                    last = Some(target);
                }
            }
        }
        plan.work = if events.is_empty() { Work::Animations(animations) } else { Work::Events(events) };
        Ok(plan)
    }

    fn event(
        &self,
        found: usize,
        target: &Target,
        steps: &[&Step],
        rows: &mut Vec<PlanRow>,
    ) -> Result<Option<PlannedEvent>, String> {
        let text = self.text();
        let Some(event) = target.event() else { return Ok(None) };
        let old = (event.start_time, event.end_time);
        let mut new = old;
        let read = target.def.as_deref().map(|def| (def, def.parameters(event, target.time_act().big_endian)));
        let read = read.and_then(|(def, read)| Some((def, read?)));
        // In the order that the steps come to them
        let mut changed: Vec<(&String, &tae::ParameterTemplate, ParamValue)> = Vec::new();
        for step in steps {
            if step.is_time() {
                new = step.times(text, new)?;
                continue;
            }
            let (def, (layout, values)) =
                read.as_ref().ok_or_else(|| self.skip("TAE_MassEditTool_Skip_No_Template"))?;
            let (key, parameter) = self.parameter(layout, &step.field)?;
            let at = changed.iter().position(|(other, ..)| *other == key).unwrap_or_else(|| {
                changed.push((key, parameter, values[key].clone()));
                changed.len() - 1
            });
            let default = || default_of(def, event.event_type, parameter);
            changed[at].2 = step.parameter(text, parameter, &changed[at].2, default)?;
        }
        if new.1 < new.0 {
            return Err(self.skip("TAE_MassEditTool_Skip_End_Before_Start"));
        }
        let name = target.name();
        let mut row = |field: &str, old: &str, new: &str| {
            rows.push(PlanRow { found, text: format!("{name}  {field}: {old} -> {new}") });
        };
        for (key, old, new) in
            [("TAE_PropertiesWindow_Start_Time", old.0, new.0), ("TAE_PropertiesWindow_End_Time", old.1, new.1)]
        {
            if old != new {
                row(&text(key, &[]), &time_text(old), &time_text(new));
            }
        }
        let mut parameters = Vec::new();
        if let Some((def, (_, values))) = &read {
            for (key, parameter, value) in changed {
                let before = &values[key];
                if same_value(before, &value) {
                    continue;
                }
                let field = self.reader.display_name(def, event.event_type, &parameter.name);
                row(field, &shown_value(parameter, before), &shown_value(parameter, &value));
                parameters.push((key.clone(), before.clone(), value));
            }
        }
        Ok((old != new || !parameters.is_empty()).then_some(PlannedEvent { found, old, new, parameters }))
    }

    /// One by its internal name. Those that always have the same value can't be changed.
    fn parameter<'a>(
        &self,
        layout: &'a EventTemplate,
        name: &str,
    ) -> Result<(&'a String, &'a tae::ParameterTemplate), String> {
        let mut parameters = layout.parameters.iter().filter(|(_, parameter)| parameter.value_to_assert.is_none());
        let found = parameters.find(|(_, parameter)| parameter.name == name);
        found.ok_or_else(|| (self.text())("TAE_MassEditTool_Skip_No_Field", &[name]))
    }

    fn animation(
        &self,
        found: usize,
        target: &Target,
        steps: &[&Step],
        rows: &mut Vec<PlanRow>,
    ) -> Result<Option<PlannedAnimation>, String> {
        let text = self.text();
        let data = &target.animation.data;
        let mut changed: Vec<(AnimationField, AnimationValue, AnimationValue)> = Vec::new();
        for step in steps {
            let field = fields::ANIMATION_FIELDS.into_iter().find(|field| field.name() == step.field);
            let field = field.ok_or_else(|| text("TAE_MassEditTool_Skip_No_Field", &[&step.field]))?;
            let at = match changed.iter().position(|(other, ..)| *other == field) {
                Some(at) => at,
                None => {
                    let value = field.get(data).filter(|_| field.is_stored(target.time_act().format));
                    let label = || text(field.label_key(), &[]);
                    let value = value.ok_or_else(|| text("TAE_MassEditTool_Skip_No_Animation_Field", &[&label()]))?;
                    changed.push((field, value.clone(), value));
                    changed.len() - 1
                }
            };
            changed[at].2 = step.animation(text, field, &changed[at].2)?;
        }
        changed.retain(|(_, old, new)| old != new);
        let shown = |value: &AnimationValue| match value {
            AnimationValue::Text(text) => format!("\"{text}\""),
            _ => value.text(),
        };
        let name = target.animation_name();
        rows.extend(changed.iter().map(|(field, old, new)| {
            let field = text(field.label_key(), &[]);
            PlanRow { found, text: format!("{name}  {field}: {} -> {}", shown(old), shown(new)) }
        }));
        Ok((!changed.is_empty()).then_some(PlannedAnimation { found, values: changed }))
    }

    /// The matches with the first one of each animation.
    fn animations(&self) -> impl Iterator<Item = (usize, &Target)> {
        self.targets.iter().enumerate().filter(|(at, target)| {
            let before = at.checked_sub(1).map(|before| &self.targets[before].found);
            before.is_none_or(|before| !Arc::ptr_eq(&before.animation, &target.found.animation))
        })
    }

    /// Adds an event to each animation, or one for each event. They start from the defaults of the layout, then take the usual
    /// value of each field, then the steps.
    pub fn create(&self, new: &CreateEvents, check: &dyn Fn() -> Result<()>) -> Result<MassEditPlan> {
        let CreateEvents { event_type, placement, skip_existing, .. } = *new;
        let invalid = || AppError::invalid(self.skip("TAE_MassEditTool_Create_Invalid_Times"));
        let time = |time: &str| match time.trim() {
            "" => Some(0.0),
            time => {
                let time = parse_number(time)? * if new.in_frames { f64::from(FRAME_DURATION) } else { 1.0 };
                Some(time as f32).filter(|time| time.is_finite())
            }
        };
        let times = time(&new.start).zip(time(&new.end)).ok_or_else(invalid)?;
        let layout = self.picked.as_deref().and_then(|def| def.event(event_type));
        let layout = layout.ok_or_else(|| {
            let arguments = [event_type.to_string()];
            AppError::invalid((self.text())("TAE_TemplateFit_No_Template", &[&arguments[0]]))
        })?;
        let steps: Vec<_> = new.steps.iter().filter(|step| !step.field.trim().is_empty()).collect();

        let mut plan = MassEditPlan::new(Work::Copies { copies: Vec::new(), takes_next_free: false });
        let mut events = Vec::new();
        let mut last: Option<&Target> = None;
        let mut planned: HashSet<(u32, u32)> = HashSet::new();
        let targets: Vec<_> = match placement {
            Placement::InEachAnimation => self.animations().collect(),
            Placement::AlongsideEachEvent => self.targets.iter().enumerate().collect(),
        };
        for (found, target) in targets {
            check()?;
            let (start, end, name) = match (placement, target.event()) {
                (Placement::InEachAnimation, _) => (times.0, times.1, target.animation_name()),
                (_, Some(event)) => (event.start_time + times.0, event.end_time + times.1, target.name()),
                // Only events have something alongside
                (_, None) => continue,
            };
            let is_same = last.is_some_and(|last| Arc::ptr_eq(&last.found.animation, &target.found.animation));
            if !is_same {
                planned.clear();
            }
            last = Some(target);
            let bits = ((start + 0.0).to_bits(), (end + 0.0).to_bits());
            let reason = if target.def.as_deref().and_then(|def| def.event(event_type)) != Some(layout) {
                Err(self.skip("TAE_MassEditTool_Skip_Other_Templates"))
            } else if end < start {
                Err(self.skip("TAE_MassEditTool_Skip_End_Before_Start"))
            } else if skip_existing && !planned.insert(bits) {
                // Two events at the same times would each get the same new one
                Err(self.skip("TAE_MassEditTool_Skip_Has_Same_Event"))
            } else if skip_existing
                && has_event(
                    target.without_event.as_ref().unwrap_or(&target.animation),
                    event_type,
                    placement,
                    (start, end),
                )
            {
                Err(self.skip(match placement {
                    Placement::InEachAnimation => "TAE_MassEditTool_Skip_Has_Type",
                    Placement::AlongsideEachEvent => "TAE_MassEditTool_Skip_Has_Same_Event",
                }))
            } else {
                self.new_event(target, layout, (start, end), &steps)
            };
            match reason {
                Err(reason) => plan.skips.push(Skip { found, text: target.name(), reason }),
                Ok(event) => {
                    let label = event_label(self.picked.as_deref(), event_type);
                    let text = format!("{name}  + {label}  {} -> {}", time_text(start), time_text(end));
                    plan.rows.push(PlanRow { found, text });
                    let is_counted = events.last().is_some_and(|(last, _): &(usize, _)| {
                        Arc::ptr_eq(&self.targets[*last].found.animation, &target.found.animation)
                    });
                    plan.animations += usize::from(!is_counted);
                    events.push((found, event));
                }
            }
        }
        plan.work = Work::Create { events, placement, skips_existing: skip_existing };
        Ok(plan)
    }

    fn new_event(
        &self,
        target: &Target,
        layout: &EventTemplate,
        (start, end): (f32, f32),
        steps: &[&Step],
    ) -> Result<tae::Event, String> {
        let big_endian = target.time_act().big_endian;
        let failed = |error: sb_io::Error| error.to_string();
        let bytes = layout.default_bytes(big_endian).map_err(failed)?;
        let mut values = layout.read_parameters(&bytes, big_endian).map_err(failed)?;
        let def = target.def.as_deref();
        for (key, value) in &mut values {
            let parameter = &layout.parameters[key];
            if let Some(usual) = def.and_then(|def| usual_value(def, layout.id, parameter)) {
                *value = usual;
            }
        }
        for step in steps {
            let (key, parameter) = self.parameter(layout, &step.field)?;
            let default = || default_of(def?, layout.id, parameter);
            let value = step.parameter(self.text(), parameter, &values[key], default)?;
            values.insert(key.clone(), value);
        }
        let bytes = layout.write_parameters(&values, big_endian).map_err(failed)?;
        // What the field means isn't known, so it goes by the other events of the type
        let same = target.animation.events.iter().find(|event| event.data.event_type == layout.id);
        Ok(tae::Event::new(start, end, layout.id, same.map_or(0, |event| event.data.unk04), bytes))
    }

    /// Copies the animations, each under its ID plus the offset.
    pub fn copies(&self, offset: &str, takes_next_free: bool, check: &dyn Fn() -> Result<()>) -> Result<MassEditPlan> {
        let invalid = |_| AppError::invalid(self.skip("TAE_MassEditTool_Duplicate_Invalid_Offset"));
        let offset: i64 = offset.trim().parse().map_err(invalid)?;
        let mut plan = MassEditPlan::new(Work::Copies { copies: Vec::new(), takes_next_free });
        let mut copies = Vec::new();
        let mut used = self.ids.clone();
        let mut last = 0;
        for (found, target) in self.animations() {
            check()?;
            let of = target.time_act();
            // They are in the order of the matches
            while !Arc::ptr_eq(&used[last].0, of) {
                last += 1;
            }
            let ids = &mut used[last].1;
            let old = target.animation.data.id;
            let new = old.wrapping_add(offset);
            let reason = match new {
                ..0 => Some((self.text())("TAE_MassEditTool_Skip_Negative_ID", &[&new.to_string()])),
                _ if ids.contains(&new) && !takes_next_free => Some(self.skip("TAE_MassEditTool_Skip_ID_In_Use")),
                _ => None,
            };
            if let Some(reason) = reason {
                plan.skips.push(Skip { found, text: target.name(), reason });
                continue;
            }
            let new = free_id(ids, new);
            let text = format!("{}{} -> {}", of.prefix(), of.animation_name(old), of.animation_name(new));
            plan.rows.push(PlanRow { found, text });
            copies.push((found, new));
        }
        plan.animations = copies.len();
        plan.work = Work::Copies { copies, takes_next_free };
        Ok(plan)
    }
}

pub(super) fn ids_of(time_act: &TimeAct) -> HashSet<i64> {
    time_act.animations.iter().map(|animation| animation.data.id).collect()
}

/// The next ID from this one on that isn't used, which is used then.
pub(super) fn free_id(used: &mut HashSet<i64>, mut id: i64) -> i64 {
    while !used.insert(id) {
        id += 1;
    }
    id
}

/// Whether an animation has the event that would be added: any of the type, or one at the same times.
pub(super) fn has_event(animation: &Animation, event_type: i32, placement: Placement, times: (f32, f32)) -> bool {
    animation.events.iter().any(|event| {
        let is_same = (event.data.start_time, event.data.end_time) == times;
        event.data.event_type == event_type && (placement == Placement::InEachAnimation || is_same)
    })
}

/// What the metadata gives as the usual value of a field.
fn usual_value(def: &TimeActDef, event_type: i32, parameter: &tae::ParameterTemplate) -> Option<ParamValue> {
    let field = def.field(event_type, &parameter.name)?;
    (!field.default_value.is_empty()).then(|| parse_value(parameter, &field.default_value)).flatten()
}

fn default_of(def: &TimeActDef, event_type: i32, parameter: &tae::ParameterTemplate) -> Option<ParamValue> {
    usual_value(def, event_type, parameter).or_else(|| parameter.default_value.clone())
}

/// The layouts to pick event types from: those of the source that the view shows, or of the characters.
pub(super) fn picker_def(project: &Project, view: u32) -> Result<Option<&Arc<TimeActDef>>> {
    let banks = project.parts.get::<TimeActBanks>()?;
    let assets = project.parts.get::<TimeActAssets>()?;
    let shown = project.parts.get::<TimeActViews>()?.get(view)?.source();
    let shown = shown.and_then(|source| banks.source(source).ok());
    let source = shown.or_else(|| banks.sources(SourceKind::Character).next());
    Ok(source.and_then(|source| assets.def(&source.name)))
}

/// Without a plan that can be applied.
pub(super) fn not_ready(project: &Project) -> AppError {
    AppError::refused(words(project, "TAE_MassEditTool_Changes_Stale", &[]))
}
