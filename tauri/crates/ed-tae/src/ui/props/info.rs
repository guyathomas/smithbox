//! What the panel shows around its grids.

use std::collections::HashSet;

use sb_contract::{DocId, Project, Result};
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::tae_data::{
    identical_events, importers, preview_forced, text_of, why_no_layout, TimeActAssets, TimeActBanks,
};
use crate::tae_edit::numbers::{end_text_at, frame_text_at, FRAME_DURATION};
use crate::tae_edit::{words, TimeActViews};

/// More changes than these are only counted.
const LISTED_CHANGES: usize = 64;

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "PropertiesOfView")]
pub struct OfProperties {
    pub view: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "FilterTimeActProperties")]
pub struct FilterProperties {
    pub view: u32,
    pub text: String,
    pub exact: bool,
}

/// What a view has selected, for the tabs of the properties. It changes with every `view-changed` of the view, and with its
/// `docs`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TimeActProperties {
    pub time_act: Option<u32>,
    pub time_act_name: String,
    pub animation: Option<u32>,
    pub animation_name: String,
    /// The events that are edited: those selected when all are of one type, or else the first.
    pub events: Vec<u32>,
    /// How many are selected.
    pub selected: usize,
    /// All that are selected are of one type.
    pub same_type: bool,
    /// The event has no layout that fits. Its parameters are bytes.
    pub no_layout: Option<NoLayout>,
    pub filter: String,
    pub exact: bool,
    pub docs: Vec<DocId>,
    pub version: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NoLayout {
    pub event_type: i32,
    pub reason: Option<String>,
    pub is_empty: bool,
    /// Its type has a layout, which can be put on it anyway.
    pub forced: Option<ForcedLayout>,
}

/// What putting the layout on an event changes. That is given up when the time act is saved.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ForcedLayout {
    pub name: String,
    /// Why it can't be: the layout can't read the event.
    pub error: Option<String>,
    pub count: usize,
    /// So many are where the layout always writes the same.
    pub fixed: usize,
    /// So many are after the end of the layout.
    pub dropped: usize,
    /// The first of them.
    pub changes: Vec<ForcedChange>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ForcedChange {
    /// `+0C`
    pub offset: String,
    pub field: String,
    /// Two digits, or `--` after the end.
    pub old: String,
    pub new: String,
}

pub(super) fn properties(project: &Project, args: OfProperties) -> Result<TimeActProperties> {
    let view = project.parts.get::<TimeActViews>()?.get(args.view)?;
    let banks = project.parts.get::<TimeActBanks>()?;
    let entry = view.entry().and_then(|entry| banks.find_entry(entry).ok());
    let entry = entry.filter(|(_, entry)| entry.time_act.is_some());
    let animation = view.animation().and_then(|animation| banks.find_animation(animation).ok());
    let events: Vec<_> =
        view.events().iter().filter_map(|event| Some(&banks.find_event(*event).ok()?.3.data)).collect();
    let same_type = events.windows(2).all(|two| two[0].event_type == two[1].event_type);
    let edited = view.events().iter().copied().take(if same_type { usize::MAX } else { 1 });
    Ok(TimeActProperties {
        time_act: entry.map(|(_, entry)| entry.uid),
        time_act_name: entry.map(|(_, entry)| entry.file.name.clone()).unwrap_or_default(),
        animation: animation.map(|(.., animation)| animation.uid),
        animation_name: animation.map(|(source, entry, one)| source.animation_name(entry, one)).unwrap_or_default(),
        events: edited.collect(),
        selected: events.len(),
        same_type,
        no_layout: view.events().first().map(|event| no_layout(project, *event)).transpose()?.flatten(),
        filter: view.property_filter().text.clone(),
        exact: view.property_filter().exact,
        docs: entry.and_then(|(source, _)| source.open()).map(|open| open.doc).into_iter().collect(),
        version: project.version(),
    })
}

fn no_layout(project: &Project, event: u32) -> Result<Option<NoLayout>> {
    let (source, entry, _, event) = project.parts.get::<TimeActBanks>()?.find_event(event)?;
    let def = project.parts.get::<TimeActAssets>()?.def(&source.name);
    let (event, big_endian) = (&event.data, entry.big_endian());
    if def.is_some_and(|def| def.fitting(event, big_endian).is_some()) {
        return Ok(None);
    }
    let layout = def.and_then(|def| def.event(event.event_type));
    let text = text_of(project.shared.get::<Localization>());
    let mode = project.shared.get::<Settings>().time_act_editor.TimeActEditor_Field_Name_Mode;
    let forced = def.zip(layout).map(|(def, layout)| {
        let name = layout.name.clone();
        let changes = match preview_forced(event, layout, big_endian) {
            Ok(changes) => changes,
            Err(error) => return ForcedLayout { name, error: Some(error), ..ForcedLayout::default() },
        };
        let hex = |byte: Option<u8>| byte.map_or_else(|| "--".to_owned(), |byte| format!("{byte:02X}"));
        let field = |field: &str| def.display_name(event.event_type, field, mode).to_owned();
        let changed = |change: &crate::tae_data::ByteChange| ForcedChange {
            offset: format!("+{:02X}", change.offset),
            field: match (&change.new, &change.field) {
                (None, _) => words(project, "TAE_PropertiesWindow_Force_Template_Dropped", &[]),
                (_, Some(name)) if change.is_fixed => {
                    words(project, "TAE_PropertiesWindow_Force_Template_Fixed", &[&name.as_str()])
                }
                (_, name) => field(name.as_deref().unwrap_or_default()),
            },
            old: hex(change.old),
            new: hex(change.new),
        };
        ForcedLayout {
            name,
            error: None,
            count: changes.len(),
            fixed: changes.iter().filter(|change| change.is_fixed).count(),
            dropped: changes.iter().filter(|change| change.new.is_none()).count(),
            changes: changes.iter().take(LISTED_CHANGES).map(changed).collect(),
        }
    });
    Ok(Some(NoLayout {
        event_type: event.event_type,
        reason: why_no_layout(event, layout, big_endian, &text),
        is_empty: event.parameter_bytes.is_empty(),
        forced,
    }))
}

/// Where a change would be seen too.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
pub struct PropertyLinks {
    /// How many there are.
    pub text: String,
    pub links: Vec<PropertyLink>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PropertyLink {
    pub label: String,
    pub time_act_name: String,
    pub animation: u32,
    pub event: Option<u32>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct ImportersOf {
    pub animation: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct IdenticalTo {
    pub event: u32,
    pub same_times: bool,
}

/// The animations that play the motion of this one, or its events too.
pub(super) fn imported_by(project: &Project, args: ImportersOf) -> Result<PropertyLinks> {
    let (source, ..) = project.parts.get::<TimeActBanks>()?.find_animation(args.animation)?;
    let importers = importers(source, args.animation);
    if importers.is_empty() {
        let text = words(project, "TAE_PropertiesWindow_Imported_By_None", &[]);
        return Ok(PropertyLinks { text, links: Vec::new() });
    }
    let events = importers.iter().filter(|link| link.with_events).count();
    let link = |link: &crate::tae_data::ImportLink| {
        let entry = source.entry(link.entry)?;
        let animation = entry.time_act.as_ref()?.animation(link.animation)?;
        let kind = if link.with_events { "Events" } else { "Motion" };
        let kind = words(project, &format!("TAE_PropertiesWindow_Imported_By_{kind}"), &[]);
        Some(PropertyLink {
            label: format!("{}  {kind}", source.animation_name(entry, animation)),
            time_act_name: entry.file.name.clone(),
            animation: animation.uid,
            event: None,
        })
    };
    Ok(PropertyLinks {
        text: words(project, "TAE_PropertiesWindow_Imported_By_Count", &[&importers.len(), &events]),
        links: importers.iter().filter_map(link).collect(),
    })
}

/// The events of the source that are like this one.
pub(super) fn identical(project: &Project, args: IdenticalTo) -> Result<PropertyLinks> {
    let banks = project.parts.get::<TimeActBanks>()?;
    let (source, _, owner, _) = banks.find_event(args.event)?;
    let active = project.parts.get::<TimeActViews>()?.active();
    let frame = crate::viewport::timing(project, active, owner.uid).map_or(FRAME_DURATION, |t| t.0);
    let same: HashSet<_> = identical_events(source, args.event, args.same_times).into_iter().collect();
    if same.is_empty() {
        let text = words(project, "TAE_PropertiesWindow_Identical_Events_None", &[]);
        return Ok(PropertyLinks { text, links: Vec::new() });
    }
    let to_end = words(project, "TAE_PropertiesWindow_Time_To_End", &[]);
    let (mut links, mut animations) = (Vec::with_capacity(same.len()), 0);
    for (entry, time_act) in source.entries().iter().filter_map(|entry| Some((entry, entry.time_act.as_ref()?))) {
        for animation in &time_act.animations {
            let before = links.len();
            for event in animation.events.iter().filter(|event| same.contains(&event.uid)) {
                let (start, end) =
                    (frame_text_at(event.data.start_time, frame), end_text_at(&event.data, &to_end, frame));
                links.push(PropertyLink {
                    label: format!("{}  {start} - {end}", source.animation_name(entry, animation)),
                    time_act_name: entry.file.name.clone(),
                    animation: animation.uid,
                    event: Some(event.uid),
                });
            }
            animations += usize::from(links.len() > before);
        }
    }
    let text = words(project, "TAE_PropertiesWindow_Identical_Events_Count", &[&links.len(), &animations]);
    Ok(PropertyLinks { text, links })
}
