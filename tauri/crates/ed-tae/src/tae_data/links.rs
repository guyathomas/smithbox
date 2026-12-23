//! What leads to an animation or event from elsewhere in its source, so that a change to something shared can be seen to
//! reach further (`TimeActReverseLinks.cs`).

use super::compare::{ends_equal, parameters_equal};
use super::sources::TimeActSource;

/// An animation that plays the motion of another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportLink {
    pub entry: u32,
    pub animation: u32,
    /// It has the events of the other one too.
    pub with_events: bool,
}

/// The animations of a source that import the one with this id. They name it by its full ID, so an import only leads to
/// the same source.
pub fn importers(source: &TimeActSource, animation: u32) -> Vec<ImportLink> {
    let all = || {
        let entries = source.entries().iter().filter_map(|entry| Some((entry, entry.time_act.as_ref()?)));
        entries.flat_map(|(entry, time_act)| time_act.animations.iter().map(move |animation| (entry, animation)))
    };
    let Some((entry, target)) = all().find(|(_, other)| other.uid == animation) else { return Vec::new() };
    let id = entry.full_id(source.rules, target);
    all()
        .filter(|(_, other)| other.uid != animation)
        .filter_map(|(entry, other)| {
            let import = other.import().filter(|import| import.id == id)?;
            Some(ImportLink { entry: entry.uid, animation: other.uid, with_events: import.with_events })
        })
        .collect()
}

/// The events of a source with the type, Unk04 and parameters of this one, and with its times too if asked. Without the
/// event itself.
pub fn identical_events(source: &TimeActSource, event: u32, same_times: bool) -> Vec<u32> {
    let time_acts = || source.entries().iter().filter_map(|entry| entry.time_act.as_ref());
    let all = || time_acts().flat_map(|time_act| &time_act.animations).flat_map(|animation| &animation.events);
    let Some(target) = all().find(|other| other.uid == event) else { return Vec::new() };
    let target = &target.data;
    all()
        .filter(|other| {
            let (is_itself, other) = (other.uid == event, &other.data);
            !is_itself
                && other.event_type == target.event_type
                && other.unk04 == target.unk04
                && (!same_times || other.start_time == target.start_time && ends_equal(other, target))
                && parameters_equal(&other.parameter_bytes, &target.parameter_bytes)
        })
        .map(|other| other.uid)
        .collect()
}
