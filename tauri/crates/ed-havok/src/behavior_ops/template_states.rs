use std::collections::{HashMap, HashSet};

use fancy_regex::Regex;
use sb_contract::{ProjectType, Result};

use super::animations::AnimationName;
use super::duplicate::Duplicate;
use super::edit::{BehaviorEdit, Operation};
use super::placement::Placement;
use super::template_animations::Added;
use super::templates::BehaviorTemplate;
use crate::behavior_core::Behavior;
use crate::doc_model::{gone, Place};

/// A state that new ones can be copies of (`HavokStateTemplatePlanner.Candidate`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateState {
    pub state: Place,
    pub name: String,
    /// The animation id of its selector, as it is written in its name: `3000` of `Attack3000`. The names of the selector and of the
    /// events have it too.
    pub id: String,
    /// The events of the wildcards to it. `#40` for one that isn't there.
    pub events: Vec<String>,
    /// The categories of its clips.
    pub categories: Vec<i64>,
}

/// Which states to add: `count` ones with the animation ids `first`, `first + step` and so on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateInputs {
    pub first: i32,
    pub count: i32,
    pub step: i32,
    pub category: i64,
}

/// A state that a template can add (`HavokStateTemplatePlanner.Row`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateRow {
    /// The id of the animation that it plays.
    pub animation: i64,
    pub name: String,
    /// `a000_003040`
    pub animation_name: String,
    /// The events of its wildcards.
    pub events: Vec<StateEvent>,
    /// Whether the state machine has a state with this name. Then it isn't added.
    pub exists: bool,
    /// How many selectors of the state machine have the animation id already.
    pub users: usize,
    /// Whether the edit adds it, which the user can change.
    pub include: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateEvent {
    pub name: String,
    /// Whether the file has it, so that it is used and not added.
    pub exists: bool,
}

impl TemplateState {
    /// Which one is copied when the user doesn't choose: the first with a clip of the category, or else the first.
    pub fn usual(states: &[Self], category: i64) -> Option<&Self> {
        states.iter().find(|state| state.categories.contains(&category)).or(states.first())
    }

    /// A name of the state or of something that belongs to it, for a copy: with another id in it. `None` when the id isn't in it.
    pub fn rename(&self, name: &str, id: i64) -> Option<String> {
        name.contains(&self.id).then(|| name.replace(&self.id, &id.to_string()))
    }
}

impl StateRow {
    pub fn is_added(&self) -> bool {
        self.include && !self.exists
    }
}

impl<'a> Behavior<'a> {
    /// The first state machine with a name.
    pub fn find_machine(&self, name: &str) -> Option<&'a Place> {
        let mut objects = self.symbols.objects().iter();
        objects.find(|place| self.class_name(place) == "hkbStateMachine" && self.text(place, "name") == name)
    }

    /// The states of a state machine that a template can copy, in their order: those with a name of the template, a selector whose
    /// animation id is the one in the name, a clip and a wildcard to them. In Elden Ring `Attack3110` plays the animation 3000,
    /// so not every state with such a name will do.
    pub fn template_states(&self, template: &BehaviorTemplate, machine: &Place) -> Vec<TemplateState> {
        let Ok(pattern) = Regex::new(&template.template_match) else { return Vec::new() };
        // .NET counts the groups with a name after the others
        let group = pattern.capture_names().skip(1).position(|name| name.is_none()).unwrap_or(0) + 1;
        let state = |state: Place| {
            let name = self.text(&state, "name");
            let id = pattern.captures(name).ok()??.get(group)?.as_str();
            let (selector, _) = self.state_selector(&state).ok()?;
            if id.trim().parse() != Ok(self.int(&selector, "animId")) {
                return None;
            }
            let events = self.wildcards_to(machine, self.int(&state, "stateId")).map(|wildcard| {
                let event = self.int(&wildcard, "eventId");
                self.event_name(event).map_or_else(|| format!("#{event}"), str::to_owned)
            });
            let events: Vec<_> = events.collect();
            let mut seen = HashSet::new();
            let categories = self.clips_of(&selector).filter_map(|clip| self.clip_category(&clip));
            let categories: Vec<_> = categories.filter(|category| seen.insert(*category)).collect();
            let will_do = !events.is_empty() && !categories.is_empty();
            will_do.then(|| TemplateState { name: name.to_owned(), id: id.to_owned(), events, categories, state })
        };
        self.states(machine).filter_map(state).collect()
    }

    /// Plans to add states that are copies of one of a state machine. One row for each.
    pub fn plan_states(
        &self,
        game: ProjectType,
        machine: &Place,
        template: &TemplateState,
        inputs: &StateInputs,
    ) -> Vec<StateRow> {
        let names: HashSet<_> = self.state_names(machine).map(|(_, name)| name).collect();
        let mut users: HashMap<i64, usize> = HashMap::new();
        for selector in &self.symbols.selectors {
            if self.owning_state_machine(selector).as_ref() == Some(machine) {
                *users.entry(i64::from(self.int(selector, "animId"))).or_default() += 1;
            }
        }
        let event = |name: &String, id| {
            let name = template.rename(name, id).unwrap_or_else(|| name.clone());
            StateEvent { exists: self.find_event(&name).is_some(), name }
        };
        let row = |index: i32| {
            let animation = i64::from(inputs.first) + i64::from(index) * i64::from(inputs.step);
            let name = template.rename(&template.name, animation);
            let name = name.unwrap_or_else(|| format!("{}_{animation}", template.name));
            let exists = names.contains(&*name);
            StateRow {
                animation,
                name,
                animation_name: AnimationName::of(game, inputs.category).with_id(animation),
                events: template.events.iter().map(|name| event(name, animation)).collect(),
                exists,
                users: users.get(&animation).copied().unwrap_or(0),
                include: !exists,
            }
        };
        (0..inputs.count).map(row).collect()
    }
}

/// A state that was added, and what its wildcards need.
struct NewState {
    machine: Place,
    id: i32,
    /// The wildcards to the state that it is a copy of.
    wildcards: Vec<Place>,
}

impl Operation<'_> {
    /// Copies a state with its selector and one clip, which is of the category, for another animation.
    fn add_template_state(&mut self, template: &TemplateState, row: &StateRow, category: i64) -> Result<NewState> {
        let behavior = self.behavior;
        let not_selector = |class| self.refuse("HAVOK_NewAction_Error_Not_Selector", &[&class]);
        let (selector, placement) = behavior.state_selector(&template.state).map_err(not_selector)?;
        let Placement::State { machine, .. } = &placement else { return Err(gone()) };
        let name = template.rename(behavior.text(&selector, "name"), row.animation);
        let copy = Duplicate {
            name: &name.unwrap_or_else(|| format!("{}_CMSG", row.name)),
            state_name: &row.name,
            animation: Some(row.animation),
            category: Some(category),
            ..Duplicate::default()
        };
        self.duplicate(&selector, &placement, &copy)?;
        let old = behavior.int(&template.state, "stateId");
        Ok(NewState {
            machine: machine.clone(),
            id: behavior.free_state_id(machine),
            wildcards: behavior.wildcards_to(machine, old).collect(),
        })
    }

    /// Copies a wildcard for a new state. Its event has the name of the old one with the id of the new state, and is added when there
    /// is none.
    fn add_template_wildcard(
        &mut self,
        template: &TemplateState,
        wildcard: &Place,
        new: &NewState,
        animation: i64,
    ) -> Result<()> {
        let event = self.behavior.event_name(self.behavior.int(wildcard, "eventId"));
        let Some(name) = event.and_then(|event| template.rename(event, animation)) else {
            let event = event.unwrap_or("-");
            return Err(self.refuse("HAVOK_Templates_Error_Event_Name", &[&event, &template.id]));
        };
        let event = match self.behavior.find_event(&name) {
            Some(event) => event,
            None => self.add_event(&name)?,
        };
        let wildcards = self.transitions_of(&new.machine, "wildcardTransitions")?;
        let copy = self.transition_like(Some(wildcard), &wildcards, event, new.id)?;
        self.draft.push(&wildcards, copy).map(drop)
    }
}

impl BehaviorEdit<'_> {
    /// Adds the states of the rows that are included, each with a copy of every wildcard to the old one. A state without one of its
    /// wildcards stays.
    ///
    /// C# also counts those that couldn't be added.
    pub fn add_states(&mut self, template: &TemplateState, rows: &[StateRow], category: i64) -> Added {
        let mut added = Added::default();
        for row in rows.iter().filter(|row| row.is_added()) {
            let new = match self.run(|op| op.add_template_state(template, row, category)) {
                Ok(new) => new,
                Err(error) => {
                    added.errors.push(error);
                    continue;
                }
            };
            added.count += 1;
            // All of this is added at the ends of lists, so the old wildcards stay where they are
            for wildcard in &new.wildcards {
                let copy = self.run(|op| op.add_template_wildcard(template, wildcard, &new, row.animation));
                added.errors.extend(copy.err());
            }
        }
        added
    }
}
