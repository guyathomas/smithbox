use std::collections::VecDeque;

use sb_contract::Result;

use super::animations::AnimationName;
use super::edit::{is_blank, Operation};
use super::events::Event;
use super::placement::Placement;
use crate::behavior_core::{is_state, Behavior, Copier};
use crate::doc_model::{gone, Place};

/// How many objects above one its state is looked for.
const MAX_DEPTH: usize = 7;

/// What a copy of a selector or a state machine is to be.
#[derive(Debug, Clone, Copy, Default)]
pub struct Duplicate<'a> {
    pub name: &'a str,
    /// The name of the new state, for one that a state has.
    pub state_name: &'a str,
    /// Copies what is shared with the rest of the file too.
    pub copy_shared: bool,
    /// The animation id of a copied `CustomManualSelectorGenerator`. Its clips are copied then, to play the new animation.
    pub animation: Option<i64>,
    /// Keeps only one clip, that of this category or else the first, and moves it to the category.
    pub category: Option<i64>,
}

/// A new action: a state with a selector that plays one animation.
#[derive(Debug, Clone, Copy)]
pub struct NewAction<'a> {
    pub state_name: &'a str,
    pub selector_name: &'a str,
    pub animation: i64,
    /// The event of a wildcard transition to the new state.
    pub event: Option<Event<'a>>,
}

impl Behavior<'_> {
    /// The state to copy for a new action, when an object is selected: itself, or the nearest one above it.
    pub fn template_state(&self, object: &Place) -> Option<Place> {
        let is_state = |place: &Place| self.record(place).is_some_and(is_state);
        if is_state(object) {
            return Some(object.clone());
        }
        let mut open = VecDeque::from([(object, 0)]);
        let mut seen = std::collections::HashSet::from([object]);
        while let Some((object, depth)) = open.pop_front() {
            if depth == MAX_DEPTH {
                continue;
            }
            for parent in self.symbols.parents(object) {
                if is_state(parent) {
                    return Some(parent.clone());
                }
                if seen.insert(parent) {
                    open.push_back((parent, depth + 1));
                }
            }
        }
        None
    }

    /// The selector that a state plays, and where it is held. The error is the class of what it plays instead.
    pub fn state_selector(&self, state: &Place) -> std::result::Result<(Place, Placement), &'static str> {
        let (selector, class) = self.played_generator(state).ok_or("-")?;
        if class != "CustomManualSelectorGenerator" {
            return Err(class);
        }
        let mut placements = self.placements(&selector).into_iter();
        let is_there = |placement: &Placement| matches!(placement, Placement::State { state: of, .. } if of == state);
        let placement = placements.find(is_there).ok_or(class)?;
        Ok((selector, placement))
    }
}

impl Operation<'_> {
    /// Copies a selector or a state machine where it is held: to the end of the list of a selector, or in a new state, which has
    /// the transitions of the old one. All down from there to the object is copied. Gives the copy of the object.
    pub fn duplicate(&mut self, object: &Place, placement: &Placement, new: &Duplicate) -> Result<Place> {
        let behavior = self.behavior;
        if let Placement::Unsupported { .. } = placement {
            return Err(sb_contract::AppError::refused(placement.text(behavior, &self.context.words)));
        }
        if is_blank(new.name) {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_No_Name", &[]));
        }
        let is_selector = behavior.class_name(object) == "CustomManualSelectorGenerator";
        let old = i64::from(behavior.int(object, "animId"));
        let animation = new.animation.filter(|animation| is_selector && *animation != old);
        let mut clips: Vec<_> = animation.iter().flat_map(|_| behavior.clips_of(object)).collect();

        let (list, root, chain) = match placement {
            Placement::State { state, machine, chain } => (self.states_for(machine, new.state_name)?, state, chain),
            Placement::List { selector, chain } => {
                (self.list(selector, "generators").ok_or_else(gone)?, chain.first().ok_or_else(gone)?, chain)
            }
            Placement::Unsupported { .. } => return Err(gone()),
        };
        let always = chain.iter().chain(&clips).filter_map(Place::as_object);
        let mut copier = Copier::new(behavior, !new.copy_shared).always(always);
        let copy = copier.copy(&mut self.draft, root)?;
        let copied = copier.copy_of(object).ok_or_else(gone)?;
        self.draft.set_field(&copied, "name", new.name)?;

        if let Some(animation) = animation {
            self.draft.set_field(&copied, "animId", animation)?;
            if let Some(category) = new.category {
                let is_it = |clip: &&Place| behavior.clip_category(clip) == Some(category);
                if let Some(keep) = clips.iter().find(is_it).or(clips.first()).cloned() {
                    self.drop_clips(&copied, clips.iter().filter(|clip| **clip != keep), &copier)?;
                    clips = vec![keep];
                }
            }
            for clip in &clips {
                let name = behavior.text(clip, "animationName");
                let Some(parts) = AnimationName::parse(name) else {
                    return Err(self.refuse("HAVOK_BehaviorActions_Error_Clip_Animation_Name", &[&name]));
                };
                let parts = AnimationName { category: new.category.unwrap_or(parts.category), ..parts };
                let clip_copy = copier.copy_of(clip).ok_or_else(gone)?;
                self.play(&clip_copy, clip, &parts.with_id(animation), parts.category)?;
            }
        }

        if let Placement::State { state, machine, .. } = placement {
            let state = copier.copy_of(state).ok_or_else(gone)?;
            self.draft.set_field(&state, "name", new.state_name)?;
            self.draft.set_field(&state, "stateId", behavior.free_state_id(machine))?;
        }
        self.draft.push(&list, copy)?;
        Ok(copied)
    }

    /// Takes the copies of clips out of the copy of their selector.
    fn drop_clips<'c>(
        &mut self,
        selector: &Place,
        clips: impl Iterator<Item = &'c Place>,
        copier: &Copier,
    ) -> Result<()> {
        let list = self.list(selector, "generators").ok_or_else(gone)?;
        for clip in clips.filter_map(|clip| copier.copy_of(clip)?.as_object()) {
            let generators = selector.targets_in(&self.draft, "generators");
            let is_it = |generator: &Option<Place>| generator.as_ref().and_then(Place::as_object) == Some(clip);
            if let Some(index) = generators.iter().position(is_it) {
                self.draft.remove(&list, index)?;
            }
        }
        Ok(())
    }

    /// Adds an action like that of a state: a copy of the state and its selector that plays another animation, and a wildcard
    /// transition to it like the one to that state. Gives the new selector.
    pub fn new_action(&mut self, template: &Place, new: &NewAction) -> Result<Place> {
        let behavior = self.behavior;
        let not_selector = |class| self.refuse("HAVOK_NewAction_Error_Not_Selector", &[&class]);
        let (selector, placement) = behavior.state_selector(template).map_err(not_selector)?;
        let Placement::State { machine, .. } = &placement else { return Err(gone()) };
        let copy = Duplicate {
            name: new.selector_name.trim(),
            state_name: new.state_name.trim(),
            animation: Some(new.animation),
            ..Duplicate::default()
        };
        let new_selector = self.duplicate(&selector, &placement, &copy)?;
        if let Some(event) = new.event {
            let event = self.event(match event {
                Event::New(name) => Event::New(name.trim()),
                known => known,
            })?;
            let transitions = self.transitions_of(machine, "wildcardTransitions")?;
            let mut like = behavior.wildcards_to(machine, behavior.int(template, "stateId"));
            let like = like.next().or_else(|| behavior.wildcards(machine).next_back());
            let to = behavior.free_state_id(machine);
            let transition = self.transition_like(like.as_ref(), &transitions, event, to)?;
            self.draft.push(&transitions, transition)?;
        }
        Ok(new_selector)
    }
}
