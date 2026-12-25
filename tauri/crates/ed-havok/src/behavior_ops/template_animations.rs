use std::collections::{HashMap, HashSet};

use sb_contract::{AppError, ProjectType};
use sb_havok::profile;
use serde::Serialize;
use ts_rs::TS;

use super::animations::AnimationName;
use super::edit::BehaviorEdit;
use super::templates::BehaviorTemplate;
use crate::behavior_core::{same, Behavior};
use crate::doc_model::Place;

/// The new category for a template, and which animations it gets (`HavokTemplatePlanner.Inputs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryInputs {
    pub category: i64,
    /// The category whose clips are copied. Without one, or in a selector that has no clip of it, that is the first clip.
    pub reference: Option<i64>,
    pub animations: CategoryAnimations,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CategoryAnimations {
    /// Those of some groups of the template, by their index.
    Groups(Vec<usize>),
    /// All that the reference has, and only in the selectors that have it.
    Reference,
}

/// What there is to do for an animation of the new category (`HavokTemplatePlanner.cs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryRow {
    pub animation: i64,
    /// `a650_040000`
    pub name: String,
    /// The first of the chosen groups that has it, or the reference: `a025`.
    pub group: String,
    pub status: CategoryStatus,
    /// The selectors with the animation id that have clips and an offset type of the template.
    pub targets: Vec<CategoryTarget>,
    /// Whether the edit does it, which the user can change.
    pub include: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "BehaviorTemplateStatus")]
pub enum CategoryStatus {
    /// At least one selector gets the clip.
    Add,
    /// All have it.
    Registered,
    /// It would need a new state.
    NoSelector,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryTarget {
    pub selector: Place,
    pub offset_type: String,
    pub has_clip: bool,
    /// The clip of the reference, which the new one is a copy of.
    pub template: Option<Place>,
}

/// What came of a plan.
#[derive(Debug, Default)]
pub struct Added {
    /// How many clips or states were added.
    pub count: usize,
    /// Why others weren't.
    pub errors: Vec<AppError>,
}

/// A selector that has clips.
pub(super) struct ClipSelector {
    pub place: Place,
    pub offset_type: String,
    /// The first clip of each category.
    pub clips: HashMap<i64, Place>,
}

impl CategoryRow {
    /// The selectors that get a clip. None when the row isn't included.
    pub fn adds(&self) -> impl Iterator<Item = &CategoryTarget> {
        self.targets.iter().filter(|target| self.include && !target.has_clip)
    }
}

impl BehaviorTemplate {
    fn has_offset_type(&self, offset_type: &str) -> bool {
        self.offset_types.is_empty() || self.offset_types.iter().any(|ty| same(ty, offset_type))
    }
}

impl Behavior<'_> {
    /// What tells the game which category a selector plays: `SwordArtsCategory`, or the number when that has no name.
    pub fn offset_type(&self, selector: &Place) -> String {
        let Some(ty) = selector.field(self.document, "offsetType").and_then(|field| field.ty(self.document)) else {
            return String::new();
        };
        let value = i64::from(self.int(selector, "offsetType"));
        // The registry of Sekiro has no names for the values. They are those of Elden Ring
        let names = ty.enum_type().or_else(|| profile::ER.registry().get(&ty.identity));
        let name = names.and_then(|names| names.data().presets.iter().find(|preset| preset.value == value));
        name.map_or_else(|| value.to_string(), |preset| preset.name.to_string())
    }

    /// The selectors that have clips, by their animation ids.
    pub(super) fn selectors_with_clips(&self) -> HashMap<i64, Vec<ClipSelector>> {
        let mut selectors: HashMap<_, Vec<_>> = HashMap::new();
        for place in &self.symbols.selectors {
            let mut all = self.clips_of(place).peekable();
            if all.peek().is_none() {
                continue;
            }
            let mut clips = HashMap::new();
            for clip in all {
                if let Some(category) = self.clip_category(&clip) {
                    clips.entry(category).or_insert(clip);
                }
            }
            let selector = ClipSelector { place: place.clone(), offset_type: self.offset_type(place), clips };
            selectors.entry(i64::from(self.int(place, "animId"))).or_default().push(selector);
        }
        selectors
    }

    /// How many clips of a category the selectors have that a template is for.
    pub fn count_category_clips(&self, template: &BehaviorTemplate, category: i64) -> usize {
        let selectors = self.symbols.selectors.iter();
        let selectors = selectors.filter(|selector| template.has_offset_type(&self.offset_type(selector)));
        let clips = selectors.flat_map(|selector| self.clips_of(selector));
        clips.filter(|clip| self.clip_category(clip) == Some(category)).count()
    }

    /// Plans to add a category with a template. One row for each animation.
    pub fn plan_category(
        &self,
        game: ProjectType,
        template: &BehaviorTemplate,
        inputs: &CategoryInputs,
    ) -> Vec<CategoryRow> {
        if inputs.category < 0 {
            return Vec::new();
        }
        let mut selectors = self.selectors_with_clips();
        for selectors in selectors.values_mut() {
            selectors.retain(|selector| template.has_offset_type(&selector.offset_type));
        }
        let reference_of = |selector: &ClipSelector| selector.clips.get(&inputs.reference?).cloned();
        let is_reference = inputs.animations == CategoryAnimations::Reference;
        let animations: Vec<(i64, String)> = match &inputs.animations {
            CategoryAnimations::Reference => {
                let Some(reference) = inputs.reference else { return Vec::new() };
                let has_it = selectors.iter().filter(|(_, all)| all.iter().any(|one| reference_of(one).is_some()));
                let mut animations: Vec<_> = has_it.map(|(animation, _)| *animation).collect();
                animations.sort_unstable();
                let group = AnimationName::of(game, reference).folder();
                animations.into_iter().map(|animation| (animation, group.clone())).collect()
            }
            CategoryAnimations::Groups(chosen) => {
                let mut seen = HashSet::new();
                let groups = template.groups.iter().enumerate().filter(|(index, _)| chosen.contains(index));
                let animations = groups.flat_map(|(_, group)| group.ids.iter().map(|id| (*id, group.name.clone())));
                animations.filter(|(id, _)| seen.insert(*id)).collect()
            }
        };
        let row = |(animation, group)| {
            let selectors = selectors.get(&animation).into_iter().flatten();
            let targets = selectors.map(|selector| CategoryTarget {
                selector: selector.place.clone(),
                offset_type: selector.offset_type.clone(),
                has_clip: selector.clips.contains_key(&inputs.category),
                template: reference_of(selector),
            });
            let targets: Vec<_> = targets.filter(|target| !is_reference || target.template.is_some()).collect();
            let status = if targets.is_empty() {
                CategoryStatus::NoSelector
            } else if targets.iter().any(|target| !target.has_clip) {
                CategoryStatus::Add
            } else {
                CategoryStatus::Registered
            };
            let name = AnimationName::of(game, inputs.category).with_id(animation);
            CategoryRow { animation, name, group, status, targets, include: status == CategoryStatus::Add }
        };
        animations.into_iter().map(row).collect()
    }
}

impl BehaviorEdit<'_> {
    /// Adds the clips of the rows that are included, which were planned for this category.
    pub fn add_category(&mut self, rows: &[CategoryRow], category: i64) -> Added {
        let targets = rows.iter().flat_map(CategoryRow::adds);
        self.add_clips(targets.map(|target| (&target.selector, category, target.template.as_ref())))
    }

    /// Adds clips, each to a selector, for a category and as a copy of another one. Those that can't be added are left out.
    pub(super) fn add_clips<'p>(&mut self, clips: impl Iterator<Item = (&'p Place, i64, Option<&'p Place>)>) -> Added {
        let mut added = Added::default();
        for (selector, category, template) in clips {
            match self.run(|op| op.add_animation(selector, category, template)) {
                Ok(_) => added.count += 1,
                Err(error) => added.errors.push(error),
            }
        }
        added
    }
}
