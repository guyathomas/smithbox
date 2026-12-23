use std::collections::{HashMap, HashSet};

use sb_contract::ProjectType;

use super::animations::AnimationName;
use super::edit::BehaviorEdit;
use super::template_animations::{Added, ClipSelector};
use crate::behavior_core::Behavior;
use crate::doc_model::Place;

/// What there is to do for an animation of a time act, so that the behavior file plays it (`HavokRegistrationPlanner.cs`).
///
/// An animation `aCCC_NNNNNN` is played by a selector with the animation id N whose offset type gives the category C, through
/// its clip of that name. All selectors with an id have the same categories in the game's files, and an offset type has the same ones
/// nearly everywhere. So a selector gets a clip only when another one with its offset type has a clip of the category.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisterRow {
    /// The number of the time act: the category and the id of the animation.
    pub full_id: i64,
    pub category: i64,
    pub animation: i64,
    /// `a020_003000`
    pub name: String,
    pub status: RegisterStatus,
    /// The selectors with the animation id that have clips. Those without are for other things.
    pub targets: Vec<RegisterTarget>,
    /// Whether the edit does it, which the user can change.
    pub include: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegisterStatus {
    /// Every selector whose offset type has the category has the clip.
    Registered,
    /// At least one of them has no clip.
    Add,
    /// There are selectors, but none whose offset type has the category.
    NotAdmitted,
    /// It would need a new state.
    NoSelector,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisterTarget {
    pub selector: Place,
    pub offset_type: String,
    /// Whether the file has a clip of the category for the offset type.
    pub is_admitted: bool,
    pub has_clip: bool,
}

impl RegisterRow {
    /// The selectors that get a clip: with `all` also those whose offset type doesn't have the category. That is so as well for a
    /// row that has no others, since the user chose it. None when the row isn't included.
    pub fn adds(&self, all: bool) -> impl Iterator<Item = &RegisterTarget> {
        let all = all || self.status == RegisterStatus::NotAdmitted;
        let targets = self.targets.iter().filter(|_| self.include);
        targets.filter(move |target| !target.has_clip && (target.is_admitted || all))
    }
}

impl Behavior<'_> {
    /// Plans to register animations, by the numbers that the time acts have. One row for each, in their order.
    pub fn plan_registration(&self, game: ProjectType, animations: &[i64]) -> Vec<RegisterRow> {
        let selectors = self.selectors_with_clips();
        let mut admitted: HashMap<&str, HashSet<i64>> = HashMap::new();
        for selector in selectors.values().flatten() {
            admitted.entry(&selector.offset_type).or_default().extend(selector.clips.keys());
        }
        let size = 10_i64.pow(AnimationName::of(game, 0).id_digits as u32);
        let mut seen = HashSet::new();
        let animations = animations.iter().filter(|id| **id >= 0 && seen.insert(**id));
        let row = |full_id: &i64| {
            let (category, animation) = (full_id / size, full_id % size);
            let target = |selector: &ClipSelector| RegisterTarget {
                selector: selector.place.clone(),
                offset_type: selector.offset_type.clone(),
                is_admitted: admitted[&*selector.offset_type].contains(&category),
                has_clip: selector.clips.contains_key(&category),
            };
            let targets: Vec<_> = selectors.get(&animation).into_iter().flatten().map(target).collect();
            let status = if targets.is_empty() {
                RegisterStatus::NoSelector
            } else if targets.iter().any(|target| target.is_admitted && !target.has_clip) {
                RegisterStatus::Add
            } else if targets.iter().any(|target| target.has_clip) {
                RegisterStatus::Registered
            } else {
                RegisterStatus::NotAdmitted
            };
            RegisterRow {
                full_id: *full_id,
                category,
                animation,
                name: AnimationName::of(game, category).with_id(animation),
                status,
                targets,
                include: status == RegisterStatus::Add,
            }
        };
        animations.map(row).collect()
    }
}

impl BehaviorEdit<'_> {
    /// Adds the clips of the rows that are included. Each is a copy of the first one of its selector.
    pub fn register(&mut self, rows: &[RegisterRow], all: bool) -> Added {
        self.add_clips(rows.iter().flat_map(|row| row.adds(all).map(|target| (&target.selector, row.category, None))))
    }
}
