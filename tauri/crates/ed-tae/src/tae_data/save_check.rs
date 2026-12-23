//! Looks for problems in what a save is about to write (`TimeActSaveCheck.cs`).
//!
//! Only what the games' own files never have is one: no time act of Elden Ring, Dark Souls III or Sekiro has its animations
//! out of order or two with the same ID, and no event is outside of the groups, but in the older games whose animations have
//! none. Ends before starts, negative starts and empty groups are all found in the games' files.

use std::collections::HashMap;

use super::assets::GroupLookup;
use super::sources::TimeActSource;
use super::Text;

/// A problem in a time act.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveIssue {
    /// The time act.
    pub entry: u32,
    pub message: String,
    /// `None` when only the user can.
    pub fix: Option<SaveFix>,
}

/// What solves a problem, as an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveFix {
    /// Puts the animations of the time act in the order of their IDs.
    SortAnimations,
    /// Gives each event of this animation that is in no group one of its own.
    GroupEvents { animation: u32 },
}

/// Only the time acts that are written again are looked at: the others go back as they were read.
pub fn check_before_save(source: &TimeActSource, groups: &GroupLookup, text: &Text) -> Vec<SaveIssue> {
    let mut issues = Vec::new();
    for entry in source.entries().iter().filter(|entry| entry.is_unsaved()) {
        let Some(time_act) = &entry.time_act else { continue };
        let mut add = |message, fix| issues.push(SaveIssue { entry: entry.uid, message, fix });
        let names = [source.name.as_str(), entry.file.name.as_str()];

        if !time_act.animations.is_sorted_by_key(|animation| animation.data.id) {
            add(text("TAE_SaveCheck_Unsorted_Animations", &names), Some(SaveFix::SortAnimations));
        }
        let mut counts = HashMap::new();
        for animation in &time_act.animations {
            *counts.entry(animation.data.id).or_insert(0) += 1;
        }
        for animation in &time_act.animations {
            // Once for each ID, at its first animation
            if let Some(count) = counts.remove(&animation.data.id).filter(|count| *count > 1) {
                let name = source.animation_name(entry, animation);
                let arguments = [names[0], names[1], &name, &count.to_string()];
                add(text("TAE_SaveCheck_Duplicate_Animation_ID", &arguments), None);
            }
        }
        if !source.rules.is_loaded(entry.file.category) {
            let last = source.rules.last_loaded_name().unwrap_or_default();
            add(text("TAE_SaveCheck_Not_Loaded", &[names[0], names[1], &last]), None);
        }
        for animation in time_act.animations.iter().filter(|animation| animation.uses_groups(groups)) {
            let count = animation.events.iter().filter(|event| animation.is_ungrouped(event)).count();
            if count > 0 {
                let arguments = [names[0], &source.animation_name(entry, animation), &count.to_string()];
                let fix = SaveFix::GroupEvents { animation: animation.uid };
                add(text("TAE_SaveCheck_Ungrouped_Events", &arguments), Some(fix));
            }
        }
    }
    issues
}
