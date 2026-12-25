//! The events of an animation over time (`TimeActGraphWindow.cs`), for the timeline of the page. Times are frames there, and
//! seconds in the files.

mod edits;
mod layout;

use sb_contract::timeline::{Bar, Edit, Row};
use sb_contract::{DocId, Project, Registry, Result, VanillaStatus};
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use self::layout::{frames, shown, Shown};
use super::words;
use crate::tae_data::TimeActAssets;
use crate::tae_edit::actions::revertible_events;
use crate::tae_edit::{event_label, EventFilter, TimeActViews};

pub use edits::CopiedEvents;

pub(super) fn register(r: &mut Registry) {
    r.query("tae/graph", graph);
    r.query("tae/graph/event-types", event_types);
    r.edit("tae/graph/pick", edits::pick);
    r.edit("tae/graph/select-all", |project, args: OfGraph| edits::select_all(project, args.view));
    r.edit("tae/graph/tracks", edits::change_tracks);
    r.edit("tae/graph/drag", edits::drag);
    r.edit("tae/graph/create", edits::create);
    r.edit("tae/graph/duplicate", |project, args: OfGraph| edits::duplicate(project, args.view));
    r.edit("tae/graph/copy", |project, args: OfGraph| edits::copy(project, args.view));
    r.edit("tae/graph/paste", edits::paste);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfGraph {
    pub view: u32,
}

/// What the menu of a track does. All but the first holds for every animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
pub enum TrackChange {
    /// Selects the events of the type.
    Select {
        event_type: i32,
    },
    Collapse {
        event_type: i32,
        collapsed: bool,
    },
    Hide {
        event_type: i32,
    },
    /// Shows only this type, or those again that aren't hidden.
    Only {
        event_type: Option<i32>,
    },
    ShowAll,
}

/// What the graph of a view shows. It changes with every `view-changed` of the view, and with its `docs`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TimeActGraph {
    /// The one that is selected, also when the events are another's.
    pub animation: Option<u32>,
    pub rows: Vec<Row>,
    /// What each row belongs to.
    pub tracks: Vec<Track>,
    pub bars: Vec<Bar>,
    /// The first and the last frame that are shown.
    pub extent: (f64, f64),
    /// How many frames are played.
    pub length: f64,
    /// The events are another animation's and can't be changed here.
    pub import: Option<ImportedEvents>,
    /// The only type that is shown.
    pub only: Option<i32>,
    pub hidden_types: usize,
    /// Those selected, in the order they were selected.
    pub selected: Vec<u32>,
    /// How many of them the game has in another form.
    pub revertible: usize,
    /// How many events were copied.
    pub copied: usize,
    pub event_filter: String,
    pub docs: Vec<DocId>,
    pub version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "TimeActTrack")]
pub struct Track {
    pub event_type: i32,
    pub name: String,
    /// How many events there are of the type.
    pub count: usize,
    pub collapsed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportedEvents {
    /// What the animation that is imported is called.
    pub name: String,
    /// The one that has the events. Null when it isn't in the source.
    pub origin: Option<u32>,
    pub origin_name: Option<String>,
    /// The time act that it is in.
    pub origin_time_act: Option<String>,
}

fn graph(project: &Project, args: OfGraph) -> Result<TimeActGraph> {
    let view = project.parts.get::<TimeActViews>()?.get(args.view)?;
    let empty = TimeActGraph {
        only: view.tracks().only(),
        hidden_types: view.tracks().hidden_count(),
        copied: CopiedEvents::get(project).len(),
        event_filter: view.event_filter().to_owned(),
        version: project.version(),
        ..TimeActGraph::default()
    };
    let Some(shown) = shown(project, args.view)? else { return Ok(empty) };
    let def = project.parts.get::<TimeActAssets>()?.def(&shown.source.name).map(|def| &**def);
    let (lanes, placed) = shown.layout();

    let track = |event_type| Track {
        event_type,
        name: event_label(def, event_type),
        count: shown.events().iter().filter(|event| event.data.event_type == event_type).count(),
        collapsed: view.tracks().is_collapsed(event_type),
    };
    let tracks: Vec<_> = lanes.iter().map(|lane| track(lane.event_type)).collect();
    let row = |(lane, track): (&layout::Lane, &Track)| Row {
        id: format!("{}/{}", lane.event_type, lane.lane),
        label: match (lane.lane, track.collapsed) {
            (0, true) => words(project, "TAE_GraphWindow_Track_Collapsed_Label", &[&track.name]),
            (0, false) => track.name.clone(),
            _ => String::new(),
        },
        ..Row::default()
    };
    let rows = lanes.iter().zip(&tracks).map(row).collect();

    let filter = EventFilter::new(view.event_filter());
    let big_endian = shown.owner().is_some_and(|(entry, _)| entry.big_endian());
    let corners = corners(project, &shown);
    let selected = view.events();
    let bar = |placed: &layout::Placed| {
        let event = &placed.event.data;
        let name = &tracks[placed.row as usize].name;
        let is_dull = !filter.matches(def, event, big_endian, name);
        let end = (!event.is_infinite_end()).then(|| frames(event.end_time));
        let color = event_color(event.event_type, is_dull);
        Bar {
            label: name.clone(),
            selected: selected.contains(&placed.event.uid),
            primary: selected.len() > 1 && selected[0] == placed.event.uid,
            edit: if shown.import.is_none() { Edit::ALL } else { Edit::default() },
            locked: shown.import.is_some(),
            corner: corners(placed.event.uid),
            ..Bar::new(placed.event.uid, placed.row, frames(event.start_time), end, color)
        }
    };
    let import = shown.import.as_ref().map(|import| ImportedEvents {
        name: shown.source.rules.animation_name(import.id),
        origin: import.origin.map(|(_, animation)| animation.uid),
        origin_name: import.origin.map(|(entry, animation)| shown.source.animation_name(entry, animation)),
        origin_time_act: import.origin.map(|(entry, _)| entry.file.name.clone()),
    });
    Ok(TimeActGraph {
        animation: Some(shown.animation.uid),
        rows,
        bars: placed.iter().map(bar).collect(),
        tracks,
        extent: shown.extent(&project.shared.get::<Settings>()),
        length: shown.length(),
        import,
        selected: selected.to_vec(),
        revertible: revertible_events(project.parts.get()?, selected).len(),
        docs: shown.source.open().map(|open| open.doc).into_iter().collect(),
        ..empty
    })
}

/// The colour that marks what the game has in another form, or not at all.
fn corners<'a>(project: &Project, shown: &'a Shown) -> impl Fn(u32) -> Option<String> + 'a {
    let is_on = project.shared.get::<Settings>().time_act_editor.TimeActEditor_Display_Vanilla_Markers;
    let owner = shown.owner().filter(|_| is_on);
    let diff =
        owner.and_then(|(entry, animation)| Some((entry, animation, shown.source.animation_diff(entry, animation)?)));
    move |event| {
        let (entry, animation, diff) = diff.as_ref()?;
        let matched = diff.events(animation, shown.source.vanilla_animation(entry, animation));
        let color = match matched.status(animation.event_index(event)?) {
            VanillaStatus::Modified => "var(--ImGui_Vanilla_Modified_Text)",
            VanillaStatus::Added => "var(--ImGui_Vanilla_Added_Text)",
            _ => return None,
        };
        Some(color.to_owned())
    }
}

/// Each type has a colour of its own (`GetEventColor`). What the filter leaves out is darker and nearly grey.
pub fn event_color(event_type: i32, is_dull: bool) -> String {
    const GOLDEN_RATIO: f32 = 0.618_034;
    const SATURATION: f32 = 0.45;
    const VALUE: f32 = 0.55;
    let hue = (event_type as f32 * GOLDEN_RATIO % 1.0) * 6.0;
    let x = 1.0 - (hue % 2.0 - 1.0).abs();
    let rgb = match hue as i32 {
        0 => [1.0, x, 0.0],
        1 => [x, 1.0, 0.0],
        2 => [0.0, 1.0, x],
        3 => [0.0, x, 1.0],
        4 => [x, 0.0, 1.0],
        _ => [1.0, 0.0, x],
    };
    let mut color = rgb.map(|part: f32| (1.0 - SATURATION + part * SATURATION) * VALUE);
    if is_dull {
        let grey = color.iter().sum::<f32>() / 3.0;
        color = color.map(|part| (part + (grey - part) * 0.75) * 0.55);
    }
    let [r, g, b] = color.map(|part| (part.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// A type of event that can be added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "TimeActEventType")]
pub struct EventType {
    pub event_type: i32,
    pub name: String,
}

/// By number. None when the events of the game aren't known.
fn event_types(project: &Project, args: OfGraph) -> Result<Vec<EventType>> {
    let Some(shown) = shown(project, args.view)? else { return Ok(Vec::new()) };
    let def = project.parts.get::<TimeActAssets>()?.def(&shown.source.name);
    let events = def.and_then(|def| def.template()).into_iter().flat_map(|template| template.events.values());
    let event_type = |event: &sb_scripts::tae::EventTemplate| EventType {
        event_type: event.id,
        name: event_label(def.map(|def| &**def), event.id),
    };
    let mut types: Vec<_> = events.map(event_type).collect();
    types.sort_by_key(|event| event.event_type);
    Ok(types)
}

#[cfg(test)]
mod tests {
    use super::event_color;

    #[test]
    fn colors_are_told_apart_by_type() {
        assert_eq!(event_color(0, false), "#8c4d4d");
        assert_ne!(event_color(1, false), event_color(2, false));
        assert_ne!(event_color(1, false), event_color(1, true));
    }
}
