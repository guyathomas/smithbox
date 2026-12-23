//! What differs between two time acts (`TimeActCompare.cs`). Each can be one of an open source or of a file.

use sb_contract::VanillaStatus;
use sb_scripts::tae::{self, AnimMiniHeader, Tae};

use super::model::{Animation, Event};

/// An event of an open source or of a file.
pub trait ComparedEvent {
    fn data(&self) -> &tae::Event;
}

/// An animation of an open source or of a file.
pub trait ComparedAnimation {
    type Event: ComparedEvent;

    /// The events and groups in it don't count.
    fn data(&self) -> &tae::Animation;
    fn events(&self) -> &[Self::Event];
    fn group_count(&self) -> usize;
    fn group(&self, at: usize) -> &tae::EventGroup;
    /// The place of an event's group.
    fn group_of(&self, event: &Self::Event) -> Option<usize>;
}

impl ComparedEvent for tae::Event {
    fn data(&self) -> &tae::Event {
        self
    }
}

impl ComparedEvent for Event {
    fn data(&self) -> &tae::Event {
        &self.data
    }
}

impl ComparedAnimation for tae::Animation {
    type Event = tae::Event;

    fn data(&self) -> &tae::Animation {
        self
    }

    fn events(&self) -> &[tae::Event] {
        &self.events
    }

    fn group_count(&self) -> usize {
        self.event_groups.len()
    }

    fn group(&self, at: usize) -> &tae::EventGroup {
        &self.event_groups[at]
    }

    fn group_of(&self, event: &tae::Event) -> Option<usize> {
        event.group.filter(|group| *group < self.event_groups.len())
    }
}

impl ComparedAnimation for Animation {
    type Event = Event;

    fn data(&self) -> &tae::Animation {
        &self.data
    }

    fn events(&self) -> &[Event] {
        &self.events
    }

    fn group_count(&self) -> usize {
        self.groups.len()
    }

    fn group(&self, at: usize) -> &tae::EventGroup {
        &self.groups[at].data
    }

    fn group_of(&self, event: &Event) -> Option<usize> {
        self.group_index(event)
    }
}

pub fn headers_equal(a: &Tae, b: &Tae) -> bool {
    let name = |name: &Option<String>| name.clone().unwrap_or_default();
    a.id == b.id
        && a.event_bank == b.event_bank
        && name(&a.skeleton_name) == name(&b.skeleton_name)
        && name(&a.sib_name) == name(&b.sib_name)
        && a.flags == b.flags
}

pub fn animations_equal(a: &impl ComparedAnimation, b: &impl ComparedAnimation) -> bool {
    mini_headers_equal(&a.data().mini_header, &b.data().mini_header)
        && a.data().anim_file_name == b.data().anim_file_name
        && event_lists_equal(a.events(), b.events())
        && groups_equal(a, b)
}

/// What the editor shows of them. The bytes left over in some files don't count.
pub fn mini_headers_equal(a: &AnimMiniHeader, b: &AnimMiniHeader) -> bool {
    match (a, b) {
        (AnimMiniHeader::Standard(a), AnimMiniHeader::Standard(b)) => {
            a.is_loop_by_default == b.is_loop_by_default
                && a.imports_hkx == b.imports_hkx
                && a.allow_delay_load == b.allow_delay_load
                && a.import_hkx_source_anim_id == b.import_hkx_source_anim_id
        }
        (AnimMiniHeader::ImportOtherAnim { .. }, AnimMiniHeader::ImportOtherAnim { .. }) => a == b,
        _ => false,
    }
}

pub fn event_lists_equal(a: &[impl ComparedEvent], b: &[impl ComparedEvent]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| events_equal(a.data(), b.data()))
}

/// The groups are the same, and each event is in the group at the same place.
///
/// The data block of some groups of Armored Core VI counts too, which it doesn't in the C# program: a new group in the place
/// of such a one doesn't have it, so the animation isn't the game's.
pub fn groups_equal(a: &impl ComparedAnimation, b: &impl ComparedAnimation) -> bool {
    let same_group = |at: usize| {
        let (a, b) = (a.group(at), b.group(at));
        // A file can leave out an entity with nothing in it
        a.group_type == b.group_type
            && a.cutscene_entity.clone().unwrap_or_default() == b.cutscene_entity.clone().unwrap_or_default()
            && a.raw_group_data.as_deref().unwrap_or_default() == b.raw_group_data.as_deref().unwrap_or_default()
    };
    let mut events = a.events().iter().zip(b.events());
    a.group_count() == b.group_count()
        && a.events().len() == b.events().len()
        && (0..a.group_count()).all(same_group)
        && events.all(|(event, other)| a.group_of(event) == b.group_of(other))
}

/// Without the group, which is compared with the animation: a reverted event is never left marked as changed.
pub fn events_equal(a: &tae::Event, b: &tae::Event) -> bool {
    a.event_type == b.event_type
        && a.start_time == b.start_time
        && ends_equal(a, b)
        && a.unk04 == b.unk04
        && parameters_equal(&a.parameter_bytes, &b.parameter_bytes)
}

/// As they are stored: an infinite end is another than the time that stands for it.
pub fn ends_equal(a: &tae::Event, b: &tae::Event) -> bool {
    a.stored_end_time() == b.stored_end_time()
}

/// The lengths can differ by padding, which is always zero.
pub fn parameters_equal(a: &[u8], b: &[u8]) -> bool {
    without_padding(a) == without_padding(b)
}

fn without_padding(bytes: &[u8]) -> &[u8] {
    &bytes[..bytes.iter().rposition(|byte| *byte != 0).map_or(0, |last| last + 1)]
}

/// The events of an animation matched with those of another version. Events have no ID, so they are lined up as a diff of
/// two lists is: the longest run of identical events anchors the match, and between anchors the others pair up with events
/// of the same type. Those are the modified ones.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventMatch {
    /// For each event, by place, the one that it is in the other version. `None` for an added one.
    pub pairs: Vec<Option<EventPair>>,
    /// The places of the events of the other version that are gone.
    pub removed: Vec<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventPair {
    /// The place in the other version.
    pub other: usize,
    pub is_same: bool,
}

impl EventMatch {
    /// By the place of the event.
    pub fn status(&self, event: usize) -> VanillaStatus {
        match self.pairs.get(event).copied().flatten() {
            Some(pair) if pair.is_same => VanillaStatus::Unchanged,
            Some(_) => VanillaStatus::Modified,
            None => VanillaStatus::Added,
        }
    }

    fn paired(&self) -> usize {
        self.pairs.iter().flatten().count()
    }

    fn same(&self) -> usize {
        self.pairs.iter().flatten().filter(|pair| pair.is_same).count()
    }

    pub fn added_count(&self) -> usize {
        self.pairs.len() - self.paired()
    }

    pub fn modified_count(&self) -> usize {
        self.paired() - self.same()
    }
}

/// Most events have an identical one somewhere, so there is more than one longest run. Which twin anchors decides whether
/// an edited one finds its event, so both ways to break the ties are tried. The one that pairs more events is kept, then
/// the one with more identical pairs, then the first.
pub fn match_events(current: &[impl ComparedEvent], other: &[impl ComparedEvent]) -> EventMatch {
    let current: Vec<_> = current.iter().map(ComparedEvent::data).collect();
    let other: Vec<_> = other.iter().map(ComparedEvent::data).collect();
    let first = match_with(&current, &other, true);
    // Nothing is left over to pair differently
    if first.added_count() == 0 || first.removed.is_empty() {
        return first;
    }
    let second = match_with(&current, &other, false);
    if (second.paired(), second.same()) > (first.paired(), first.same()) {
        second
    } else {
        first
    }
}

type Key<'a> = (i32, u32, u32, i32, &'a [u8]);

/// Identical events have the same. Floats count by their bits.
fn key(event: &tae::Event) -> Key<'_> {
    let end = event.stored_end_time().to_bits();
    (event.event_type, event.start_time.to_bits(), end, event.unk04, without_padding(&event.parameter_bytes))
}

fn match_with(current: &[&tae::Event], other: &[&tae::Event], prefers_current: bool) -> EventMatch {
    let (n, m) = (current.len(), other.len());
    let current_keys: Vec<_> = current.iter().map(|event| key(event)).collect();
    let other_keys: Vec<_> = other.iter().map(|event| key(event)).collect();

    // The length of the longest common run from each pair of places on
    let width = m + 1;
    let mut lengths = vec![0u32; (n + 1) * width];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lengths[i * width + j] = if current_keys[i] == other_keys[j] {
                lengths[(i + 1) * width + j + 1] + 1
            } else {
                lengths[(i + 1) * width + j].max(lengths[i * width + j + 1])
            };
        }
    }

    let mut result = EventMatch { pairs: vec![None; n], removed: Vec::new() };
    let mut is_used = vec![false; m];
    let (mut i, mut j) = (0, 0);
    let mut gap = (0, 0);
    while i < n && j < m {
        if current_keys[i] == other_keys[j] {
            pair_gap(current, other, (gap.0..i, gap.1..j), &mut result, &mut is_used);
            result.pairs[i] = Some(EventPair { other: j, is_same: true });
            is_used[j] = true;
            (i, j) = (i + 1, j + 1);
            gap = (i, j);
            continue;
        }
        let (without_current, without_other) = (lengths[(i + 1) * width + j], lengths[i * width + j + 1]);
        if without_current > without_other || prefers_current && without_current == without_other {
            i += 1;
        } else {
            j += 1;
        }
    }
    pair_gap(current, other, (gap.0..n, gap.1..m), &mut result, &mut is_used);
    result.removed = (0..m).filter(|j| !is_used[*j]).collect();
    result
}

type Gap = (std::ops::Range<usize>, std::ops::Range<usize>);

/// The events between two anchors pair with those of the same type between them, the most alike first: an edit usually
/// changes one value. Ties go to the closest place.
fn pair_gap(
    current: &[&tae::Event],
    other: &[&tae::Event],
    (in_current, in_other): Gap,
    result: &mut EventMatch,
    is_used: &mut [bool],
) {
    let mut candidates = Vec::new();
    for i in in_current.clone() {
        for j in in_other.clone().filter(|j| other[*j].event_type == current[i].event_type) {
            let distance = (i - in_current.start).abs_diff(j - in_other.start);
            candidates.push((i, j, similarity(current[i], other[j]), distance));
        }
    }
    candidates.sort_by(|a, b| b.2.total_cmp(&a.2).then(a.3.cmp(&b.3)));
    for (i, j, ..) in candidates {
        if !is_used[j] && result.pairs[i].is_none() {
            result.pairs[i] = Some(EventPair { other: j, is_same: false });
            is_used[j] = true;
        }
    }
}

/// How alike two events of one type are: a point for each of start, end and Unk04 that match, two for the parameters as a
/// whole, and up to one more for the share of parameter bytes that match.
fn similarity(a: &tae::Event, b: &tae::Event) -> f64 {
    let points = [a.start_time == b.start_time, ends_equal(a, b), a.unk04 == b.unk04];
    let score = points.into_iter().filter(|matches| *matches).count() as f64;
    let (a, b) = (&a.parameter_bytes, &b.parameter_bytes);
    let length = a.len().max(b.len());
    if length == 0 {
        return score + 3.0;
    }
    let byte = |bytes: &[u8], at: usize| bytes.get(at).copied().unwrap_or(0);
    let same = (0..length).filter(|at| byte(a, *at) == byte(b, *at)).count();
    score + if same == length { 2.0 } else { 0.0 } + same as f64 / length as f64
}
