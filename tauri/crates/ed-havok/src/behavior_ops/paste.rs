use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::{AppError, Result};
use sb_havok::reflection::Type;
use sb_havok::{Record, Value};

use super::edit::Operation;
use super::placement::Placement;
use crate::behavior_core::{text, Behavior, Copier};
use crate::doc_model::{class_of, gone, Place};

impl Behavior<'_> {
    /// Whether an object is one that the user can copy, duplicate and delete: a selector, a state machine or a clip.
    pub fn is_transferable(&self, object: &Place) -> bool {
        self.is_holder(object) || self.class_name(object) == "hkbClipGenerator"
    }

    fn is_holder(&self, object: &Place) -> bool {
        matches!(self.class_name(object), "CustomManualSelectorGenerator" | "hkbStateMachine")
    }

    /// The category for a clip that is pasted into a selector: its own, or the next free one when that is taken.
    pub(super) fn category_in(&self, selector: &Place, category: Option<i64>) -> i64 {
        let is_free = |category: &i64| self.clips_of(selector).all(|clip| self.clip_category(&clip) != Some(*category));
        category.filter(is_free).unwrap_or_else(|| self.free_category(selector))
    }

    /// The name, or one made of it that no other object of the class has: `Idle_Copy`, `Idle_Copy2`.
    pub(super) fn unique_object_name(&self, class: Type, name: Arc<str>) -> Arc<str> {
        let records = self.symbols.objects().iter().filter_map(|object| self.record(object));
        let used = records.filter(|record| record.ty() == class).map(|record| text(record, "name"));
        unique_name(&used.collect(), name)
    }
}

/// The name, or one made of it that isn't used.
pub(super) fn unique_name(used: &HashSet<&str>, name: Arc<str>) -> Arc<str> {
    if !used.contains(&*name) {
        return name;
    }
    let copy = format!("{name}_Copy");
    let others = (2..).map(|number| format!("{copy}{number}"));
    let mut names = std::iter::once(copy.clone()).chain(others);
    names.find(|name| !used.contains(&**name)).map_or(name, Arc::from)
}

/// The name of an object, which an object that gets the same one shares with it.
fn name_of(record: &Record) -> Arc<str> {
    match record.get("name") {
        Some(Value::String(Some(name))) => name.clone(),
        _ => Arc::from(""),
    }
}

/// The reason why something can't be pasted, with what it is.
pub(super) fn with_label(label: &str) -> impl Fn(AppError) -> AppError + '_ {
    move |error| AppError { message: format!("{label}: {}", error.message), ..error }
}

impl Operation<'_> {
    /// Pastes a copy of a selector, a state machine or a clip of this file where another one is (`BuildPaste` in
    /// `HavokBehaviorActionsView.cs`). What is shared with the rest of the file stays shared. Gives the copy.
    ///
    /// A clip goes into the selector that is the target, or that has the target, for its category or the next free one. All else goes
    /// next to the target: to the end of the list that has it, or into a new state like the one that has it.
    pub fn paste(&mut self, object: &Place, target: Option<&Place>) -> Result<Place> {
        let behavior = self.behavior;
        let label = behavior.outline_label(object);
        if behavior.class_name(object) == "hkbClipGenerator" {
            let selector = self.selector_for(target, &label)?;
            let category = behavior.category_in(&selector, behavior.clip_category(object));
            return self.add_animation(&selector, category, Some(object)).map_err(with_label(&label));
        }
        let placement = self.placement_for(target, &label)?;
        let mut copier = Copier::new(behavior, true);
        copier.copy(&mut self.draft, object)?;
        let copy = copier.copy_of(object).ok_or_else(gone)?;
        self.place_generator(&copy, &placement).map_err(with_label(&label))?;
        Ok(copy)
    }

    /// The selector that a clip is pasted into.
    pub(super) fn selector_for(&self, target: Option<&Place>, label: &str) -> Result<Place> {
        let selector = target.and_then(|target| match self.behavior.class_name(target) {
            "CustomManualSelectorGenerator" => Some(target),
            "hkbClipGenerator" => self.behavior.clip_selectors(target).next(),
            _ => None,
        });
        selector.cloned().ok_or_else(|| self.refuse("HAVOK_BehaviorActions_Error_Paste_Clip_Target", &[&label]))
    }

    /// Where all but a clip is pasted: the first place of the target that something can be put at.
    pub(super) fn placement_for(&self, target: Option<&Place>, label: &str) -> Result<Placement> {
        let Some(target) = target.filter(|target| self.behavior.is_holder(target)) else {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_Paste_Generator_Target", &[&label]));
        };
        let mut placements = self.behavior.placements(target).into_iter();
        placements.find(|placement| !matches!(placement, Placement::Unsupported { .. })).ok_or_else(|| {
            self.refuse("HAVOK_BehaviorActions_Cannot_Duplicate", &[&self.behavior.outline_label(target)])
        })
    }

    /// Puts a new generator at a placement: at the end of the list of its selector, or into a copy of its state, instead of the
    /// target. Gives it a name that no other has.
    pub(super) fn place_generator(&mut self, new: &Place, placement: &Placement) -> Result<()> {
        let behavior = self.behavior;
        let generator = self.record(new).ok_or_else(gone)?;
        if !generator.ty().is_a("hkbGenerator") {
            let class = &*class_of(generator.ty()).name;
            return Err(self.refuse("HAVOK_BehaviorActions_Error_Cannot_Create", &[&class]));
        }
        let name = name_of(generator);
        let unique = behavior.unique_object_name(generator.ty(), name.clone());
        self.draft.set_field(new, "name", unique)?;
        let (state, machine, chain) = match placement {
            Placement::Unsupported { .. } => {
                return Err(AppError::refused(placement.text(behavior, &self.context.words)))
            }
            Placement::List { selector, .. } => {
                let list = self.list(selector, "generators").ok_or_else(gone)?;
                return self.draft.push(&list, new.as_object()).map(drop);
            }
            Placement::State { state, machine, chain } => (state, machine, chain),
        };
        let (target, above) = chain.split_last().ok_or_else(gone)?;
        let holder = above.last().unwrap_or(state);
        let field = behavior.field_of(holder, target).ok_or_else(gone)?;
        let mut copier = Copier::new(behavior, true).always(chain.iter().filter_map(Place::as_object));
        let copy = copier.copy(&mut self.draft, state)?;
        self.draft.set_field(&copier.copy_of(holder).ok_or_else(gone)?, &field, new.as_object())?;

        let name = if name.is_empty() { behavior.record(state).map_or(name, name_of) } else { name };
        let name = unique_name(&behavior.state_names(machine).map(|(_, name)| name).collect(), name);
        let new_state = copier.copy_of(state).ok_or_else(gone)?;
        self.draft.set_field(&new_state, "name", name)?;
        self.draft.set_field(&new_state, "stateId", behavior.free_state_id(machine))?;
        let states = self.list(machine, "states").ok_or_else(gone)?;
        self.draft.push(&states, copy).map(drop)
    }
}
