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
//! A link can't wait for a source to be read. The views keep it, and [`read`] follows it. An edit is made then also when the
//! view shows something else by that time.

use sb_contract::{Action, AppError, Changes, Description, Project, Result, TaskContext};
use sb_edit::{Compound, Edit};
use sb_scripts::tae::{AnimMiniHeader, Event, ParamValue, StandardMiniHeader};
use sb_settings::localization::Argument;

use super::actions::{
    described, AddAnimations, AddEvents, AnimationPlace, DeleteEvents, EditEvents, EventChange, EventEdit, NewEvent,
};
use super::numbers::{from_number, parse_float, short_time_text};
use super::time_map::TimeMap;
use super::{event_name, history, info, words, TimeActViews};
use crate::tae_data::{open_source, release_source, replace_ignoring_case, TimeActAssets, TimeActBanks, TimeActSource};

/// How many animations a time act's events are looked for in, when each imports them from the next.
const MOST_IMPORTS: usize = 8;

/// What a link asks for, with parts that make sense.
#[derive(Debug, Clone)]
enum Request {
    Select { id: i64 },
    Retime { id: i64, map: TimeMap, duration: f32, frame: f32 },
    AddEvent { id: i64, event_type: i32, first: i32, times: (f32, f32) },
    Copy { template: i64, new: i64 },
}

impl Request {
    /// With the character.
    fn parse<'a>(command: &[&'a str]) -> Result<(&'a str, Self)> {
        let positive =
            |text| time(text).and_then(|value| Some(value).filter(|value| *value > 0.0).ok_or_else(|| not_valid(text)));
        Ok(match *command {
            ["select", character, id, ..] => (character, Self::Select { id: number(id)? }),
            ["retime", character, id, scale, offset, duration, frame, ..] => {
                let scale = positive(scale)?;
                let map = TimeMap::affine(scale, time(offset)?);
                let (duration, frame) = (time(duration)?, positive(frame)?);
                (character, Self::Retime { id: number(id)?, map, duration, frame })
            }
            ["retimemap", character, id, map, duration, frame, ..] => {
                let map = TimeMap::parse(map).ok_or_else(|| not_valid(map))?;
                let (duration, frame) = (time(duration)?, positive(frame)?);
                (character, Self::Retime { id: number(id)?, map, duration, frame })
            }
            ["addevent", character, id, event_type, first, start, end, ..] => {
                let times = (time(start)?, time(end)?);
                if times.1 < times.0 {
                    return Err(not_valid(end));
                }
                let (event_type, first) = (number(event_type)?, number(first)?);
                (character, Self::AddEvent { id: number(id)?, event_type, first, times })
            }
            ["copyanim", character, template, new, ..] => {
                let new = Some(number(new)?).filter(|id| *id >= 0).ok_or_else(|| not_valid(new))?;
                (character, Self::Copy { template: number(template)?, new })
            }
            _ => return Err(not_known(command)),
        })
    }
}

/// A link whose source isn't read yet.
#[derive(Debug, Clone)]
pub(super) struct Waiting {
    pub view: u32,
    pub source: u32,
    character: String,
    request: Request,
    /// A closed view passes on its edits, but the next view doesn't inherit this request.
    pub(super) pending: Option<u32>,
}

/// Follows a link in the active view, or in the one that shows the source.
pub(crate) fn navigate(project: &mut Project, command: &[&str]) -> Result<()> {
    let (character, request) = Request::parse(command)?;
    let source = source_named(project, character)?.uid;
    let mut view = project.parts.get::<TimeActViews>()?.active();
    // A copy can turn out to be impossible, and then the view stays as it is
    if !matches!(request, Request::Copy { .. }) {
        view = TimeActViews::select_source(project, view, source)?;
    }
    let views = project.parts.get::<TimeActViews>()?;
    let has_to_wait = views.waiting().iter().any(|link| link.source == source)
        || project.parts.get::<TimeActBanks>()?.source(source)?.open().is_none();
    if has_to_wait {
        view = views.view_of(source).unwrap_or(view);
    }
    let pending = has_to_wait.then(|| project.new_id());
    TimeActViews::view_mut(project, view)?.pending_link = pending;
    let link = Waiting { view, source, character: character.to_owned(), request, pending };
    match has_to_wait {
        true => TimeActViews::wait(project, link),
        false => follow(project, &link, Ok(())),
    }
}

/// Follows the links that wait, and reads the source that a view shows. A link that can't be followed doesn't keep the others
/// from it, and gives the error at the end.
pub fn read(cx: &TaskContext, view: u32) -> Result<()> {
    let mut failed = None;
    let next = || cx.read(|project| Ok(project.parts.get::<TimeActViews>()?.waiting().front().map(|link| link.source)));
    while let Some(source) = next()? {
        let opened = open_source(cx, source);
        cx.check()?;
        let followed = cx.uncancellable().edit(|project| {
            // Another task can have been faster
            let Some(link) = TimeActViews::next_waiting(project, source)? else { return Ok(Ok(())) };
            let followed = follow(project, &link, opened);
            release_source(project, source)?;
            Ok(followed)
        })?;
        failed = failed.or(followed.err());
    }
    let shown = cx.read(|project| {
        let view = project.parts.get::<TimeActViews>()?.get(view);
        Ok(view.ok().and_then(|view| view.source()))
    })?;
    if let Some(source) = shown {
        open_source(cx, source)?;
        cx.uncancellable().edit(|project| {
            let now = project.parts.get::<TimeActViews>()?.get(view);
            match now.is_ok_and(|view| view.source() == Some(source)) {
                true => TimeActViews::is_read(project, view),
                // Another source was selected meanwhile
                false => release_source(project, source).map(drop),
            }
        })?;
    }
    failed.map_or(Ok(()), Err)
}

/// Where a link is followed.
struct Target<'a> {
    character: &'a str,
    source: u32,
    view: u32,
    /// Selecting from the requesting view also focuses the owner of an already-open source.
    reveal_from: Option<u32>,
}

impl Target<'_> {
    /// The animation with a full ID.
    fn find(&self, project: &Project, id: i64) -> Result<u32> {
        let source = project.parts.get::<TimeActBanks>()?.source(self.source)?;
        let missing = || {
            let arguments: [&dyn Argument; 2] = [&source.rules.animation_name(id), &self.character];
            AppError::not_found(words(project, "TAE_Command_Select_Animation_Missing", &arguments))
        };
        source.find_animation(id).map(|(_, animation)| animation.uid).ok_or_else(missing)
    }

    fn show(&self, project: &mut Project, animation: u32) -> Result<()> {
        let Some(from) = self.reveal_from else { return Ok(()) };
        let view = TimeActViews::select_source(project, from, self.source)?;
        if project.parts.get::<TimeActViews>()?.get(view)?.animation() != Some(animation) {
            TimeActViews::select_animation(project, view, Some(animation))?;
        }
        Ok(())
    }

    fn execute(&self, project: &mut Project, action: impl Action + 'static) -> Result<()> {
        let action: Box<dyn Action> = match self.reveal_from {
            Some(_) => Box::new(action),
            None => Box::new(BackgroundEdit(action)),
        };
        project.execute(history(self.view), action).map(drop)
    }
}

/// An action can select what it adds when its parent is visible. Only a later, explicit undo or redo
/// should move the selection for a link the user has already left.
struct BackgroundEdit<A>(A);

impl<A: Action> Action for BackgroundEdit<A> {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        let mut changes = self.0.apply(project, redo)?;
        if !redo {
            changes.reveal = None;
        }
        Ok(changes)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.0.undo(project)
    }

    fn describe(&self) -> Description {
        self.0.describe()
    }
}

/// Consume the request even when loading failed, leaving any newer one alone.
fn follow(project: &mut Project, link: &Waiting, opened: Result<()>) -> Result<()> {
    let view = TimeActViews::view_mut(project, link.view)?;
    let shows = view.pending_link == link.pending;
    if shows {
        view.pending_link = None;
    } else if matches!(link.request, Request::Select { .. }) {
        // A discarded selection must not cancel a newer live edit.
        return Ok(());
    }
    opened?;
    // A value that is only shown while it is dragged isn't what the actions start from
    project.take_back()?;
    let views = project.parts.get::<TimeActViews>()?;
    let view = views.view_of(link.source).unwrap_or(link.view);
    // The source could have been claimed by a different view while the copy was waiting.
    let reveal_from = (shows && (link.pending.is_none() || view == link.view)).then_some(link.view);
    let target = Target { character: &link.character, source: link.source, view, reveal_from };
    match &link.request {
        Request::Select { id } => {
            let animation = target.find(project, *id)?;
            target.show(project, animation)
        }
        Request::Retime { id, map, duration, frame } => retime(project, &target, *id, map, (*duration, *frame)),
        Request::AddEvent { id, event_type, first, times } => {
            add_event(project, &target, *id, (*event_type, *first), *times)
        }
        Request::Copy { template, new } => copy_animation(project, &target, *template, *new),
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

/// Moves the events to whole frames of the clip's new timing. An end that is open stays so. Events that would no longer play
/// are removed, and one that starts before the clip starts with it.
fn retime(
    project: &mut Project,
    target: &Target,
    id: i64,
    timing: &TimeMap,
    (duration, frame): (f32, f32),
) -> Result<()> {
    let (uid, view) = (target.find(project, id)?, target.view);
    // So that the change is in view
    target.show(project, uid)?;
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
        target.execute(project, Compound::new(description, actions))?;
        info(project, "TAE_Command_Retime_Done", &[&name, &moved, &gone]);
    }
    Ok(())
}

/// Adds an event with the defaults of its layout, and this in its first field.
fn add_event(
    project: &mut Project,
    target: &Target,
    id: i64,
    (event_type, first): (i32, i32),
    (start, end): (f32, f32),
) -> Result<()> {
    let (uid, view) = (target.find(project, id)?, target.view);
    target.show(project, uid)?;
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
        target.execute(project, add)?;
        let (start, end) = (short_time_text(start), short_time_text(end));
        info(project, "TAE_Command_Add_Event_Done", &[&event_name, &name, &start, &end]);
    }
    Ok(())
}

/// Adds the entry of an animation with the events of another one, or of the one that it has its events from. Its motion is
/// its own, so it imports nothing.
fn copy_animation(project: &mut Project, target: &Target, template: i64, new: i64) -> Result<()> {
    if let Ok(there) = target.find(project, new) {
        target.show(project, there)?;
        let name = project.parts.get::<TimeActBanks>()?.source(target.source)?.rules.animation_name(new);
        return Err(AppError::refused(words(project, "TAE_Command_Copy_Exists", &[&name])));
    }
    let template_uid = target.find(project, template)?;
    let (source, template_entry, of) = project.parts.get::<TimeActBanks>()?.find_animation(template_uid)?;
    let rules = source.rules;
    let new_name = rules.animation_name(new);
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
    let add = AddAnimations::new(project, target.view, entry.uid, copy, AnimationPlace::ById)?;
    let added = add.animations()[0];
    target.execute(project, add)?;
    target.show(project, added)?;
    info(project, "TAE_Command_Copy_Done", &[&new_name, &rules.animation_name(template), &count, &entry_name]);
    Ok(())
}
