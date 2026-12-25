//! The keys of a clip over its frames: those of the main bone, all together, a row for each bone with keys, and under them the
//! events of the time act, which can only be looked at.

use std::collections::{BTreeMap, BTreeSet};

use sb_clip::editable::{EditableClip, KeyEase, KeyTrack};
use sb_contract::timeline::{Bar, Empty, ItemId, Mark, Picked, Row, Selected, Shape, Tone};
use sb_contract::{Project, Registry, Result, TaskContext};
use sb_scripts::tae::event_color;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::clipboard::Clipboard;
use super::edits::{current, select_keys};
use super::{key_at, last_frame, load, Ease, Key, Tracks};
use crate::bank::{opened, OfClip, OpenCharacter};
use crate::checks::TimeActEvent;
use crate::page::rounded;

pub(super) fn register(r: &mut Registry) {
    r.task("animation/timeline", timeline);
    r.edit("animation/timeline/pick", pick);
    r.edit("animation/timeline/select-all", |project, args: OfClip| {
        let clip = current(project, args.clip)?;
        select_keys(project, args.clip, all_keys(&clip).collect())
    });
    r.edit("animation/timeline/select-key", |project, args: SelectKey| {
        let clip = current(project, args.clip)?;
        let track = Tracks::new(opened(project)?, &clip).selected(project).first().copied();
        let key = track.map(|track| (track, args.frame)).filter(|key| key_at(&clip, key.0, key.1).is_some());
        select_keys(project, args.clip, key.into_iter().collect())
    });
}

const GOLD: &str = "rgb(255 199 41)";

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfAnimationTimeline")]
#[serde(rename_all = "camelCase")]
struct TimelineArgs {
    clip: u32,
    /// With a row for each bone that has keys.
    bone_rows: bool,
    events: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "PickAnimationKeys")]
#[serde(rename_all = "camelCase")]
struct PickArgs {
    clip: u32,
    /// As it is shown, for the rows of a box.
    bone_rows: bool,
    pick: Picked,
}

/// Of the main bone.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SelectAnimationKey")]
struct SelectKey {
    clip: u32,
    frame: i32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct AnimationTimeline {
    clip: u32,
    frames: usize,
    /// In seconds.
    frame_duration: f32,
    rows: Vec<Row>,
    /// The bone of each row with keys. Null for the first two, which aren't about one bone. The rows after these have events.
    bones: Vec<Option<i32>>,
    marks: Vec<Mark>,
    /// What each mark stands for, as a text.
    mark_names: Vec<String>,
    bars: Vec<Bar>,
    /// What there is to say about each bar.
    bar_tips: Vec<String>,
    /// The frames with keys of the main bone.
    key_frames: Vec<i32>,
    /// The name of the active layer, if there are others.
    layer: Option<String>,
    selection: KeySelection,
    /// Whether keys were copied.
    can_paste: bool,
    /// Why there are no events, or where they are from.
    events: Option<String>,
}

/// The keys that are selected.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationKeySelection")]
struct KeySelection {
    count: usize,
    /// What they have in common: null when they differ or there are none.
    ease: Option<SharedEase>,
    /// That of the clip.
    default: Ease,
}

#[derive(Debug, Clone, Copy, Serialize, TS)]
#[ts(rename = "SharedKeyEase")]
struct SharedEase {
    /// Null for that of the clip.
    own: Option<Ease>,
}

fn all_keys(clip: &EditableClip) -> impl Iterator<Item = Key> + '_ {
    clip.active().keys.iter().flat_map(|(track, keys)| keys.iter().map(|key| (*track, key.frame)))
}

/// The tracks with keys in the order of the rows.
fn keyed(tracks: &Tracks) -> Vec<KeyTrack> {
    let mut keyed: Vec<_> = tracks.clip.active().keys.keys().copied().collect();
    keyed.sort_by_key(|track| (*track != KeyTrack::Root, tracks.bone(*track)));
    keyed
}

/// The keys that a mark stands for. None when they are gone.
pub(super) fn keys_of(tracks: &Tracks, id: &str) -> Vec<Key> {
    let mut parts = id.split('/').skip(1);
    let (Some(track), Some(frame)) = (parts.next(), parts.next().and_then(|frame| frame.parse().ok())) else {
        return Vec::new();
    };
    let track = match track {
        "all" => return all_keys(tracks.clip).filter(|key| key.1 == frame).collect(),
        "root" => KeyTrack::Root,
        track => match track.parse() {
            Ok(track) => KeyTrack::Bone(track),
            Err(_) => return Vec::new(),
        },
    };
    key_at(tracks.clip, track, frame).map(|_| (track, frame)).into_iter().collect()
}

fn track_id(track: Option<KeyTrack>) -> String {
    match track {
        None => "all".to_owned(),
        Some(KeyTrack::Root) => "root".to_owned(),
        Some(KeyTrack::Bone(track)) => track.to_string(),
    }
}

fn pick(project: &mut Project, args: PickArgs) -> Result<()> {
    let clip = current(project, args.clip)?;
    let open = opened(project)?;
    let tracks = Tracks::new(open, &clip);
    let mut keys = tracks.selected_keys(project, open, args.clip);
    let of = |id: &ItemId| match id {
        ItemId::Text(id) => keys_of(&tracks, id),
        ItemId::Number(_) => Vec::new(),
    };
    match &args.pick {
        Picked::Only { id } => keys = of(id).into_iter().collect(),
        Picked::Add { id } => keys.extend(of(id)),
        Picked::Toggle { id } => {
            let picked = of(id);
            if picked.iter().all(|key| keys.contains(key)) {
                keys.retain(|key| !picked.contains(key));
            } else {
                keys.extend(picked);
            }
        }
        Picked::None => keys.clear(),
        Picked::Box { rows: (first, last), span, add } => {
            if !add {
                keys.clear();
            }
            let bones = if args.bone_rows { keyed(&tracks) } else { Vec::new() };
            let main = tracks.selected(project).first().copied();
            for row in *first..=(*last).min(bones.len() as u32 + 1) {
                let track = match row {
                    0 => main,
                    1 => None,
                    row => Some(bones[row as usize - 2]),
                };
                if row == 0 && track.is_none() {
                    continue;
                }
                let is_in = |key: &Key| track.is_none_or(|track| track == key.0) && span.takes_mark(f64::from(key.1));
                keys.extend(all_keys(&clip).filter(is_in));
            }
        }
    }
    select_keys(project, args.clip, keys)
}

fn timeline(cx: TaskContext, args: TimelineArgs) -> Result<AnimationTimeline> {
    load(&cx, args.clip)?;
    cx.read(|project| shown(project, args))
}

fn shown(project: &Project, args: TimelineArgs) -> Result<AnimationTimeline> {
    let open = opened(project)?;
    // Decoded before
    let clip = crate::bank::editable_clip(project, args.clip)?;
    let tracks = Tracks::new(open, &clip);
    let words = tracks.words;
    let selected = tracks.selected_keys(project, open, args.clip);
    let main = tracks.selected(project).first().copied();

    let name = main.map_or_else(|| words.get("ANIM_Timeline_Row_None").to_owned(), |track| tracks.name(track));
    let mut rows = vec![
        Row { id: "main".to_owned(), label: name, ..Row::default() },
        Row {
            id: "all".to_owned(),
            label: words.get("ANIM_Timeline_Row_All").to_owned(),
            tone: Some(Tone::Dull),
            ..Row::default()
        },
    ];
    let mut bones = vec![None, None];
    let mut marks = Marks { tracks: &tracks, selected: &selected, marks: Vec::new(), names: Vec::new() };
    if let Some(track) = main {
        marks.add("main", 0, Some(track), GOLD, 5.0);
    }
    marks.add("all", 1, None, "var(--kit-muted)", 3.5);
    for track in if args.bone_rows { keyed(&tracks) } else { Vec::new() } {
        let (row, is_main) = (rows.len() as u32, Some(track) == main);
        marks.add("bone", row, Some(track), if is_main { GOLD } else { "var(--kit-text)" }, 4.0);
        rows.push(Row {
            id: track_id(Some(track)),
            label: tracks.name(track),
            tone: is_main.then_some(Tone::Active),
            ..Row::default()
        });
        bones.push(Some(tracks.bone(track)));
    }
    let Marks { marks, names: mark_names, .. } = marks;

    let mut timeline = AnimationTimeline {
        clip: args.clip,
        frames: clip.frame_count(),
        frame_duration: clip.frame_duration,
        rows,
        bones,
        marks,
        mark_names,
        bars: Vec::new(),
        bar_tips: Vec::new(),
        key_frames: main
            .and_then(|track| clip.active().keys.get(&track))
            .map(|keys| keys.iter().map(|key| key.frame).collect())
            .unwrap_or_default(),
        layer: (clip.layers.len() > 1).then(|| clip.active().name.clone()),
        selection: selection(&clip, &selected),
        can_paste: project.parts.get::<Clipboard>().is_ok_and(|clipboard| !clipboard.keys.is_empty()),
        events: None,
    };
    if args.events {
        add_events(open, &clip, args.clip, &mut timeline)?;
    }
    Ok(timeline)
}

fn selection(clip: &EditableClip, selected: &BTreeSet<Key>) -> KeySelection {
    let mut eases = selected.iter().filter_map(|key| Some(key_at(clip, key.0, key.1)?.ease));
    let first = eases.next();
    let ease = first.filter(|first| eases.all(|ease| ease == *first));
    KeySelection {
        count: selected.len(),
        ease: ease.map(|own| SharedEase { own: own.map(Into::into) }),
        default: clip.ease.into(),
    }
}

struct Marks<'a> {
    tracks: &'a Tracks<'a>,
    selected: &'a BTreeSet<Key>,
    marks: Vec<Mark>,
    names: Vec<String>,
}

impl Marks<'_> {
    /// Those of a track, or of all with a mark for each frame. `size` is in pixels at the usual size of the text.
    fn add(&mut self, kind: &str, row: u32, track: Option<KeyTrack>, color: &str, size: f32) {
        let clip = self.tracks.clip;
        let mut frames: BTreeMap<i32, Vec<KeyTrack>> = BTreeMap::new();
        for (of, frame) in all_keys(clip).filter(|key| track.is_none_or(|track| track == key.0)) {
            frames.entry(frame).or_default().push(of);
        }
        let of = track_id(track);
        for (frame, keys) in frames {
            let count = keys.iter().filter(|track| self.selected.contains(&(**track, frame))).count();
            let is_hold = |track: &KeyTrack| {
                key_at(clip, *track, frame).is_some_and(|key| key.ease.unwrap_or(clip.ease) == KeyEase::Hold)
            };
            self.marks.push(Mark {
                shape: if keys.iter().all(is_hold) { Shape::Square } else { Shape::Diamond },
                size: Some(size / 14.0),
                selected: match count {
                    0 => Selected::No,
                    count if count == keys.len() => Selected::Yes,
                    _ => Selected::Some,
                },
                ..Mark::new(format!("{kind}/{of}/{frame}"), row, f64::from(frame), color)
            });
            self.names.push(match keys[..] {
                [track] => self.tracks.name(track),
                _ => self.tracks.words.format("ANIM_Timeline_Key_Count", &[&keys.len()]),
            });
        }
    }
}

/// The events by type, each in the first row of its type that is free. They have the times of the time act, so after a change of
/// the clip's timing they show where they fall now.
fn add_events(open: &OpenCharacter, clip: &EditableClip, id: u32, timeline: &mut AnimationTimeline) -> Result<()> {
    let words = &open.character.format.words;
    let animation = open.source(id)?.animation_id;
    let Some(events) = open.time_acts.events(animation) else {
        timeline.events = Some(words.get("ANIM_Timeline_Events_None").to_owned());
        return Ok(());
    };
    if let Some(from) = open.time_acts.imported_from(animation) {
        let name = open.clips().iter().find(|clip| clip.animation_id == from).map(|clip| clip.name.clone());
        let name = name.unwrap_or_else(|| from.to_string());
        timeline.events = Some(words.format("ANIM_Timeline_Events_Imported", &[&name]));
    } else if events.is_empty() {
        timeline.events = Some(words.get("ANIM_Timeline_Events_Empty").to_owned());
    }
    if clip.frame_duration <= 0.0 {
        return Ok(());
    }

    let mut types: BTreeMap<i32, Vec<&TimeActEvent>> = BTreeMap::new();
    for event in events {
        types.entry(event.event_type).or_default().push(event);
    }
    let last = f64::from(last_frame(clip).max(1));
    for (event_type, mut events) in types {
        events.sort_by(|a, b| a.start.total_cmp(&b.start));
        let name = open.time_acts.event_name(event_type).map_or_else(|| event_type.to_string(), str::to_owned);
        let first_row = timeline.rows.len();
        // Where each row is free again
        let mut ends: Vec<f32> = Vec::new();
        for event in events {
            let row = ends.iter().position(|end| *end <= event.start + 1e-4).unwrap_or_else(|| {
                ends.push(0.0);
                timeline.rows.push(Row {
                    id: format!("event {event_type}/{}", ends.len()),
                    empty: Empty::Scrub,
                    ..Row::default()
                });
                ends.len() - 1
            });
            ends[row] = if event.is_open_ended { f32::MAX } else { event.end.max(event.start + clip.frame_duration) };

            let (start, end) = (event.start / clip.frame_duration, event.end / clip.frame_duration);
            let is_past = f64::from(start) > last;
            let number = timeline.bars.len();
            timeline.bars.push(Bar {
                label: name.clone(),
                locked: true,
                outline: is_past.then(|| "var(--ImGui_Warning_Text_Color)".to_owned()),
                ..Bar::new(
                    format!("event {number}"),
                    (first_row + row) as u32,
                    // One after the last frame is a sliver there
                    f64::from(start).min(last - 0.01),
                    (!event.is_open_ended).then(|| f64::from(end).min(last)),
                    event_color(event_type, false),
                )
            });
            let end = if event.is_open_ended {
                words.get("ANIM_Timeline_Event_Open_End").to_owned()
            } else {
                rounded(end, 1)
            };
            let mut tip = words.format("ANIM_Timeline_Event_Hover", &[&name, &rounded(start, 1), &end]);
            if is_past {
                tip = format!("{tip}\n{}", words.get("ANIM_Timeline_Event_Past_End"));
            }
            timeline.bar_tips.push(tip);
        }
    }
    Ok(())
}
