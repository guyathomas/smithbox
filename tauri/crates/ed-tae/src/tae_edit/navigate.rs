//! Links to an animation, and the edits that other editors ask for with one (`TimeActCommandQueue.cs`). Characters and assets
//! are given by name, and animations by their full ID.
//!
//! - `tae/select/c0000/3000` shows the animation.
//! - `tae/retime/c0000/3000/<scale>/<offset>/<duration>/<frame>` moves its events as its clip was changed. The times are in
//!   seconds; the last two are the length of the clip and of one frame.
//! - `tae/retimemap/c0000/3000/<old>:<new>;<old>:<new>/<duration>/<frame>` is the same with a [`TimeMap`].
//! - `tae/addevent/c0000/3000/<type>/<first field>/<start>/<end>` adds an event.
//! - `tae/copyanim/c0000/<template>/<new>` makes the entry of a new animation from another one's.
//!
//! A link can't wait for a source to be read. The view keeps it, and [`read`] follows it.

use sb_contract::{Action, AppError, Project, Result, TaskContext};
use sb_edit::{Compound, Edit};
use sb_scripts::tae::{AnimMiniHeader, Event, ParamValue, StandardMiniHeader};

use super::actions::{
    described, AddAnimations, AddEvents, AnimationPlace, DeleteEvents, EditEvents, EventChange, EventEdit, NewEvent,
};
use super::numbers::{from_number, parse_float, short_time_text};
use super::time_map::TimeMap;
use super::{event_name, history, info, words, TimeActViews};
use crate::tae_data::{open_source, replace_ignoring_case, TimeActAssets, TimeActBanks, TimeActSource};

/// How many animations a time act's events are looked for in, when each imports them from the next.
const MOST_IMPORTS: usize = 8;

/// Follows a link in the active view, or in the one that shows the source.
pub(crate) fn navigate(project: &mut Project, command: &[&str]) -> Result<()> {
    let Some(("select" | "retime" | "retimemap" | "addevent" | "copyanim", character)) =
        command.first().copied().zip(command.get(1))
    else {
        return Err(not_known(command));
    };
    let source = source_named(project, character)?.uid;
    let view = project.parts.get::<TimeActViews>()?.active();
    let view = TimeActViews::select_source(project, view, source)?;
    if project.parts.get::<TimeActBanks>()?.source(source)?.open().is_none() {
        return TimeActViews::wait(project, view, command.iter().map(|part| (*part).to_owned()).collect());
    }
    follow(project, view, command)
}

/// Reads the source that a view shows, and follows the link that waited for it.
pub fn read(cx: &TaskContext, view: u32) -> Result<()> {
    let source = cx.read(|project| Ok(project.parts.get::<TimeActViews>()?.get(view)?.source()))?;
    let Some(source) = source else { return Ok(()) };
    open_source(cx, source)?;
    cx.edit(|project| {
        // Another source can have been selected meanwhile
        if project.parts.get::<TimeActViews>()?.get(view)?.source() != Some(source) {
            return Ok(());
        }
        match TimeActViews::is_read(project, view)? {
            Some(link) => follow(project, view, &link.iter().map(String::as_str).collect::<Vec<_>>()),
            None => Ok(()),
        }
    })
}

/// Follows a link into the source that the view shows, which is open.
fn follow(project: &mut Project, view: u32, command: &[&str]) -> Result<()> {
    // A value that is only shown while it is dragged isn't what the actions start from
    project.take_back()?;
    match *command {
        ["select", character, id, ..] => select(project, view, character, number(id)?).map(drop),
        ["retime", character, id, scale, offset, duration, frame, ..] => {
            let scale = Some(time(scale)?).filter(|scale| *scale > 0.0).ok_or_else(|| not_valid(scale))?;
            let map = TimeMap::affine(scale, time(offset)?);
            retime(project, view, (character, number(id)?), &map, (time(duration)?, time(frame)?))
        }
        ["retimemap", character, id, map, duration, frame, ..] => {
            let map = TimeMap::parse(map).ok_or_else(|| not_valid(map))?;
            retime(project, view, (character, number(id)?), &map, (time(duration)?, time(frame)?))
        }
        ["addevent", character, id, event_type, first, start, end, ..] => {
            let times = (time(start)?, time(end)?);
            if times.1 < times.0 {
                return Err(not_valid(end));
            }
            add_event(project, view, (character, number(id)?), (number(event_type)?, number(first)?), times)
        }
        ["copyanim", character, template, new, ..] => {
            copy_animation(project, view, character, number(template)?, number(new)?)
        }
        _ => Err(not_known(command)),
    }
}

fn not_known(command: &[&str]) -> AppError {
    AppError::unsupported(format!("The Time Act Editor has no link \"{}\"", command.join("/")))
}

fn not_valid(part: &str) -> AppError {
    AppError::invalid(format!("\"{part}\" doesn't belong in this link"))
}

fn number<T: std::str::FromStr>(text: &str) -> Result<T> {
    text.trim().parse().map_err(|_| not_valid(text))
}

fn time(text: &str) -> Result<f32> {
    parse_float(text).filter(|time| time.is_finite()).ok_or_else(|| not_valid(text))
}

/// The source of a character or asset, in any case.
pub(super) fn find_source<'a>(banks: &'a TimeActBanks, name: &str) -> Option<&'a TimeActSource> {
    banks.model_sources().find(|source| source.name.eq_ignore_ascii_case(name))
}

fn source_named<'a>(project: &'a Project, name: &str) -> Result<&'a TimeActSource> {
    let banks = project.parts.get::<TimeActBanks>()?;
    find_source(banks, name).ok_or_else(|| {
        // They are found in the background
        let key = match banks.is_scanning() {
            true => "TAE_Command_Select_Source_Scanning",
            false => "TAE_Command_Select_Source_Missing",
        };
        AppError::not_found(words(project, key, &[&name]))
    })
}

/// Selects an animation with its time act, and gives its uid.
fn select(project: &mut Project, view: u32, character: &str, id: i64) -> Result<u32> {
    let source = source_named(project, character)?;
    let Some((_, animation)) = source.find_animation(id) else {
        let arguments: [&dyn sb_settings::localization::Argument; 2] = [&source.rules.animation_name(id), &character];
        return Err(AppError::not_found(words(project, "TAE_Command_Select_Animation_Missing", &arguments)));
    };
    let animation = animation.uid;
    if project.parts.get::<TimeActViews>()?.get(view)?.animation() != Some(animation) {
        TimeActViews::select_animation(project, view, Some(animation))?;
    }
    Ok(animation)
}

/// Moves the events to whole frames of the clip's new timing. An end that is open stays so. Events that would no longer play
/// are removed, and one that starts before the clip starts with it.
fn retime(
    project: &mut Project,
    view: u32,
    (character, id): (&str, i64),
    timing: &TimeMap,
    (duration, frame): (f32, f32),
) -> Result<()> {
    if frame <= 0.0 {
        return Err(not_valid(&frame.to_string()));
    }
    // So that the change is in view
    let uid = select(project, view, character, id)?;
    let (source, _, animation) = project.parts.get::<TimeActBanks>()?.find_animation(uid)?;
    let name = source.rules.animation_name(id);
    if let AnimMiniHeader::ImportOtherAnim { .. } = animation.data.mini_header {
        return Err(AppError::refused(words(project, "TAE_Command_Retime_Imported", &[&name])));
    }
    let map = |time: f32| (timing.map(time) / frame).round_ties_even() * frame;
    let (mut edits, mut removed) = (Vec::new(), Vec::new());
    for event in &animation.events {
        let (old, is_open) = ((event.data.start_time, event.data.end_time), event.data.is_infinite_end());
        let (start, end) = (map(old.0), if is_open { old.1 } else { map(old.1) });
        if !is_open && end <= 0.0 || start > duration + frame * 0.5 {
            removed.push(event.uid);
            continue;
        }
        let start = start.max(0.0);
        let end = if is_open { end } else { end.max(start + frame) };
        if (start, end) != old {
            edits.push(EventEdit { event: event.uid, change: EventChange::Times { start, end } });
        }
    }
    let (moved, gone) = (edits.len(), removed.len());
    let description = described(project, words(project, "TAE_History_Retime_Events", &[&name]), [uid]);
    let edits = EditEvents::new(project, view, edits, description.clone())?;
    let edits = edits.map(|edit| Box::new(edit) as Box<dyn Action>);
    let delete = DeleteEvents::new(project, view, &removed)?.map(|delete| Box::new(delete) as Box<dyn Action>);
    let actions: Vec<_> = edits.into_iter().chain(delete).collect();
    if !actions.is_empty() {
        project.execute(history(view), Box::new(Compound::new(description, actions)))?;
        info(project, "TAE_Command_Retime_Done", &[&name, &moved, &gone]);
    }
    Ok(())
}

/// Adds an event with the defaults of its layout, and this in its first field.
fn add_event(
    project: &mut Project,
    view: u32,
    (character, id): (&str, i64),
    (event_type, first): (i32, i32),
    (start, end): (f32, f32),
) -> Result<()> {
    let uid = select(project, view, character, id)?;
    let (source, entry, animation) = project.parts.get::<TimeActBanks>()?.find_animation(uid)?;
    let name = source.rules.animation_name(id);
    if let AnimMiniHeader::ImportOtherAnim { .. } = animation.data.mini_header {
        return Err(AppError::refused(words(project, "TAE_Command_Add_Event_Imported", &[&name])));
    }
    let def = project.parts.get::<TimeActAssets>()?.def(&source.name).map(|def| &**def);
    let layout = def.and_then(|def| def.event(event_type));
    let layout = layout
        .ok_or_else(|| AppError::unsupported(words(project, "TAE_Command_Add_Event_No_Template", &[&event_type])))?;
    let big_endian = entry.big_endian();
    let mut values = layout.read_parameters(&layout.default_bytes(big_endian)?, big_endian)?;
    // One that always has the same value isn't among them
    if let Some((key, value)) = layout.parameters.keys().next().and_then(|key| Some((key, values.get_mut(key)?))) {
        let converted = match value {
            ParamValue::B(_) => Some(ParamValue::B(first != 0)),
            _ => from_number(first.into(), value),
        };
        *value = converted
            .ok_or_else(|| AppError::invalid(words(project, "TAE_Command_Add_Event_Field", &[&first, &key])))?;
    }
    let same = animation.events.iter().find(|event| event.data.event_type == event_type);
    let unk04 = same.map_or(0, |event| event.data.unk04);
    let event = Event::new(start, end, event_type, unk04, layout.write_parameters(&values, big_endian)?);
    let event_name = event_name(def, &event, big_endian);
    if let Some(add) = AddEvents::new(project, view, vec![NewEvent { animation: uid, event }])? {
        project.execute(history(view), Box::new(add))?;
        let (start, end) = (short_time_text(start), short_time_text(end));
        info(project, "TAE_Command_Add_Event_Done", &[&event_name, &name, &start, &end]);
    }
    Ok(())
}

/// Adds the entry of an animation with the events of another one, or of the one that it has its events from. Its motion is
/// its own, so it imports nothing.
fn copy_animation(project: &mut Project, view: u32, character: &str, template: i64, new: i64) -> Result<()> {
    let source = source_named(project, character)?;
    let rules = source.rules;
    let new_name = rules.animation_name(new);
    if source.find_animation(new).is_some() {
        select(project, view, character, new)?;
        return Err(AppError::refused(words(project, "TAE_Command_Copy_Exists", &[&new_name])));
    }
    if new < 0 {
        return Err(not_valid(&new.to_string()));
    }
    let Some((template_entry, of)) = source.find_animation(template) else {
        return select(project, view, character, template).map(drop);
    };
    let (mut events_entry, mut events_of) = (template_entry, of);
    for _ in 0..MOST_IMPORTS {
        let AnimMiniHeader::ImportOtherAnim { import_from_anim_id, .. } = events_of.data.mini_header else { break };
        let from = rules.full_id(events_entry.file.category, import_from_anim_id.into());
        let Some(next) = source.find_animation(from) else { break };
        (events_entry, events_of) = next;
    }
    let size = rules.category_size();
    let category = new / size;
    let mut entries = source.entries().iter();
    let entry = entries.find(|entry| i64::from(entry.file.category) == category && entry.time_act.is_some());
    let entry = entry
        .ok_or_else(|| AppError::not_found(words(project, "TAE_Command_Copy_No_Time_Act", &[&new_name, &category])))?;
    // Some time acts have full IDs, and others those within their category
    let id = if of.data.id >= size { new } else { new % size };
    let template_name = source.animation_name(template_entry, of);
    let mut copy = events_of.copy_as(id, replace_ignoring_case(&of.data.anim_file_name, &template_name, &new_name));
    copy.mini_header = AnimMiniHeader::Standard(match &of.data.mini_header {
        AnimMiniHeader::Standard(header) => StandardMiniHeader {
            is_loop_by_default: header.is_loop_by_default,
            allow_delay_load: header.allow_delay_load,
            unk03: header.unk03,
            ..StandardMiniHeader::default()
        },
        AnimMiniHeader::ImportOtherAnim { .. } => StandardMiniHeader::default(),
    });
    let (count, entry_name) = (copy.events.len(), entry.file.name.clone());
    let add = AddAnimations::new(project, view, entry.uid, copy, AnimationPlace::ById)?;
    project.execute(history(view), Box::new(add))?;
    info(project, "TAE_Command_Copy_Done", &[&new_name, &rules.animation_name(template), &count, &entry_name]);
    Ok(())
}
