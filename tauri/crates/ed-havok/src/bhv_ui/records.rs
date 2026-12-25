//! The lists of a file: its states, its animation records, and the structures that nobody has decoded (`BhvStateList.cs`,
//! `BhvAnimationList.cs`, `BhvStructureList.cs`). A row of an object has the object's id.

use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{DocId, ListRow, ListSource, Project, Registry, Result};
use sb_edit::Edit;
use sb_params::format_f32_short;
use sb_scripts::bhv::{v12, Bhv, State};
use sb_settings::localization::Argument;
use serde_json::Value as Json;

use super::{matches, number, selection, shown, words, BhvViews, Row, Search};
use crate::bhv_backend::labels::{animation_label, location_label};
use crate::bhv_backend::{body_animation_slots, BhvPlace, BhvRecordKind, BhvSelection};

pub(super) fn register(r: &mut Registry) {
    r.list("bhv/states", Arc::new(States));
    r.list("bhv/animations", Arc::new(Animations));
    r.list("bhv/structures", Arc::new(Structures));
}

pub(super) fn read_i16(data: &[u8], offset: usize) -> Option<i16> {
    Some(i16::from_le_bytes(*data.get(offset..)?.first_chunk()?))
}

pub(super) fn read_i32(data: &[u8], offset: usize) -> Option<i32> {
    Some(i32::from_le_bytes(*data.get(offset..)?.first_chunk()?))
}

/// The index of the animation record that a state plays. -1 for none.
pub(super) fn animation_of(state: &State) -> i32 {
    read_i16(&state.body, v12::BODY_ANIMATION_INDEX).map_or(-1, i32::from)
}

/// The TAE animation that a record is for. `None` for a record without one, and when there is no such record.
pub(super) fn tae_animation(bhv: &Bhv, record: i32) -> Option<i32> {
    let record = bhv.animations.get(usize::try_from(record).ok()?)?;
    read_i32(record, v12::ANIMATION_ID).filter(|id| *id >= 0)
}

/// Every transition of the file that leads to a state, by the indices of its state and its own.
pub(super) fn incoming(bhv: &Bhv, state: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
    let target = number(state);
    bhv.states.iter().enumerate().flat_map(move |(from, item)| {
        let transitions = item.transitions.iter().enumerate();
        transitions
            .filter(move |(_, transition)| transition.target_state_index == target)
            .map(move |(transition, _)| (from, transition))
    })
}

/// How many transitions lead to each state.
pub(super) fn incoming_counts(bhv: &Bhv) -> Vec<usize> {
    let mut counts = vec![0; bhv.states.len()];
    for transition in bhv.states.iter().flat_map(|state| &state.transitions) {
        let target = usize::try_from(transition.target_state_index).ok();
        if let Some(count) = target.and_then(|target| counts.get_mut(target)) {
            *count += 1;
        }
    }
    counts
}

/// How many places in the bodies of states play each animation record.
pub(super) fn animation_users(bhv: &Bhv) -> Vec<usize> {
    let slots: Vec<_> = body_animation_slots(bhv).collect();
    let mut counts = vec![0; bhv.animations.len()];
    for state in &bhv.states {
        for index in slots.iter().filter_map(|slot| read_i16(&state.body, *slot)) {
            if let Some(count) = usize::try_from(index).ok().and_then(|index| counts.get_mut(index)) {
                *count += 1;
            }
        }
    }
    counts
}

pub(super) fn select_object(project: &mut Project, selection: &ListSelection) -> Result<()> {
    let Some(row) = selection.active.or(selection.ids.first().copied()) else { return Ok(()) };
    project.take_back()?;
    BhvSelection::select(project, row)
}

/// `{ text, exact }`. Cells: the index, the ID, the kind, the animation (empty for none), and how many transitions leave and
/// enter it.
struct States;

impl ListSource for States {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let Some(file) = shown(project)? else { return Ok(ListContent::default()) };
        let (bhv, filter) = (file.bhv(), Search::of(args)?.filter());
        let is_match = |index: usize, state: &State| {
            let animation = tae_animation(bhv, animation_of(state)).map(|id| id.to_string());
            let texts = [index.to_string(), state.id.to_string(), format!("kind {}", state.kind)];
            matches(&filter, &[&texts[0], &texts[1], &texts[2]])
                || animation.is_some_and(|animation| matches(&filter, &[&animation]))
        };
        let found = bhv.states.iter().enumerate().filter(|(index, state)| filter.is_empty() || is_match(*index, state));
        let rows = found.filter_map(|(state, _)| file.object(BhvPlace::State { state })).collect();
        Ok(ListContent { rows, docs: vec![file.id] })
    }

    fn rows(&self, project: &Project, _: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let Some(file) = shown(project)? else { return Ok(rows.iter().copied().map(ListRow::gone).collect()) };
        let (bhv, places, words) = (file.bhv(), file.places(), words(project));
        let incoming = incoming_counts(bhv);
        let selected = selection(project).state();
        let row = |id: &u32| {
            let Some(BhvPlace::State { state }) = places.get(id).copied() else { return ListRow::gone(*id) };
            let item = &bhv.states[state];
            let animation = animation_of(item);
            let cells = vec![
                state.to_string(),
                item.id.to_string(),
                item.kind.to_string(),
                if animation < 0 { String::new() } else { animation_label(bhv, animation, &words) },
                item.transitions.len().to_string(),
                incoming[state].to_string(),
            ];
            let is_selected = selected == Some(state);
            ListRow { selected: is_selected, active: is_selected, ..ListRow::new(*id, cells) }
        };
        Ok(rows.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, _: &Json, selection: ListSelection) -> Result<()> {
        select_object(project, &selection)
    }
}

/// `{ text, exact }`. Cells: the index, the TAE animation (empty for none), the further ones, the time of the blend, and how
/// often it is used. The two before the last are empty for files before version 10, which don't have them.
struct Animations;

impl ListSource for Animations {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let Some(file) = shown(project)? else { return Ok(ListContent::default()) };
        let (bhv, filter) = (file.bhv(), Search::of(args)?.filter());
        let is_match = |index: usize| {
            let id = tae_animation(bhv, number(index)).map(|id| id.to_string());
            matches(&filter, &[&index.to_string()]) || id.is_some_and(|id| matches(&filter, &[&id]))
        };
        let found = (0..bhv.animations.len()).filter(|index| filter.is_empty() || is_match(*index));
        let rows = found.filter_map(|animation| file.object(BhvPlace::Animation { animation })).collect();
        Ok(ListContent { rows, docs: vec![file.id] })
    }

    fn rows(&self, project: &Project, _: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let Some(file) = shown(project)? else { return Ok(rows.iter().copied().map(ListRow::gone).collect()) };
        let (bhv, places) = (file.bhv(), file.places());
        let users = animation_users(bhv);
        let target = selection(project).target();
        let row = |id: &u32| {
            let Some(place @ BhvPlace::Animation { animation }) = places.get(id).copied() else {
                return ListRow::gone(*id);
            };
            let record = &bhv.animations[animation];
            let (mut extras, mut blend) = (String::new(), String::new());
            if bhv.version >= 10 {
                let ids = (0..3).filter_map(|at| read_i32(record, v12::ANIMATION_EXTRA_IDS + 4 * at));
                let ids: Vec<_> = ids.filter(|id| *id >= 0).map(|id| id.to_string()).collect();
                extras = ids.join(", ");
                let time = read_i32(record, v12::ANIMATION_BLEND_TIME).unwrap_or_default();
                blend = format_f32_short(f32::from_bits(time.cast_unsigned()), 3);
            }
            let id_of = tae_animation(bhv, number(animation)).map(|id| id.to_string()).unwrap_or_default();
            let cells = vec![animation.to_string(), id_of, extras, blend, users[animation].to_string()];
            let is_selected = target == Some(place);
            ListRow { selected: is_selected, active: is_selected, ..ListRow::new(*id, cells) }
        };
        Ok(rows.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, _: &Json, selection: ListSelection) -> Result<()> {
        select_object(project, &selection)
    }
}

/// No arguments. One cell. The file itself, then the structs C and D and the strings, each under a row that opens them.
struct Structures;

impl ListSource for Structures {
    fn build(&self, project: &Project, _: &Json) -> Result<ListContent> {
        let Some(file) = shown(project)? else { return Ok(ListContent::default()) };
        let (bhv, views) = (file.bhv(), project.parts.get::<BhvViews>()?);
        let mut rows = vec![file.id.0];
        let mut add = |row: Row, children: &mut dyn FnMut() -> Vec<u32>| {
            let row = views.rows.id(project, &row);
            rows.push(row);
            if views.open.contains(&row) {
                rows.extend(children());
            }
        };
        let objects = |count: usize, place: fn(usize) -> BhvPlace| -> Vec<u32> {
            (0..count).filter_map(|index| file.object(place(index))).collect()
        };
        add(Row::StructCs(file.id), &mut || objects(bhv.struct_cs.len(), |index| BhvPlace::StructC { index }));
        add(Row::StructDs(file.id), &mut || objects(bhv.struct_ds.len(), |index| BhvPlace::StructD { index }));
        if let Some(strings) = &bhv.strings {
            let ids = || (0..strings.len()).map(|at| views.rows.id(project, &Row::String(file.id, at))).collect();
            add(Row::Strings(file.id), &mut { ids });
        }
        Ok(ListContent { rows, docs: vec![file.id] })
    }

    fn rows(&self, project: &Project, _: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let Some(file) = shown(project)? else { return Ok(rows.iter().copied().map(ListRow::gone).collect()) };
        let (bhv, views, words) = (file.bhv(), project.parts.get::<BhvViews>()?, words(project));
        let places = file.places();
        let target = selection(project).target();
        let row = |id: &u32| {
            let id = *id;
            let heading = |doc: DocId, text: String| match doc == file.id {
                true => ListRow { open: Some(views.open.contains(&id)), ..ListRow::new(id, vec![text]) },
                false => ListRow::gone(id),
            };
            if let Some(place) = places.get(&id).copied() {
                let (depth, text) = match place {
                    BhvPlace::File => (0, words.get("BHV_StructureList_File").to_owned()),
                    BhvPlace::StructC { index } => (1, format!("C {index}")),
                    place => (1, location_label(bhv, BhvRecordKind::StructDA, place, &words)),
                };
                let is_selected = target == Some(place);
                return ListRow { depth, selected: is_selected, active: is_selected, ..ListRow::new(id, vec![text]) };
            }
            match views.rows.of(id) {
                Some(Row::StructCs(doc)) => {
                    let arguments = [&bhv.struct_cs.len() as &dyn Argument, &bhv.struct_c_size];
                    heading(doc, words.format("BHV_StructureList_Struct_C", &arguments))
                }
                Some(Row::StructDs(doc)) => {
                    heading(doc, words.format("BHV_StructureList_Struct_D", &[&bhv.struct_ds.len()]))
                }
                Some(Row::Strings(doc)) => {
                    let count = bhv.strings.as_ref().map_or(0, Vec::len);
                    heading(doc, words.format("BHV_StructureList_Strings", &[&count]))
                }
                Some(Row::String(doc, at)) if doc == file.id => {
                    match bhv.strings.as_ref().and_then(|strings| strings.get(at)) {
                        Some(text) => ListRow { depth: 1, ..ListRow::new(id, vec![format!("{at}: {text}")]) },
                        None => ListRow::gone(id),
                    }
                }
                _ => ListRow::gone(id),
            }
        };
        Ok(rows.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, _: &Json, selection: ListSelection) -> Result<()> {
        // The headings and the strings show nothing
        let row = selection.active.or(selection.ids.first().copied());
        let is_object = row
            .is_some_and(|row| !matches!(project.parts.get::<BhvViews>().map(|views| views.rows.of(row)), Ok(Some(_))));
        if is_object {
            select_object(project, &selection)
        } else {
            Ok(())
        }
    }
}
