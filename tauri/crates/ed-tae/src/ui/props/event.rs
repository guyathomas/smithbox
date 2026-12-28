use sb_contract::list::VanillaStatus;
use sb_contract::props::Choice;
use sb_contract::{
    Action, AppError, Cell, DocId, Project, PropertyEdit, PropertyProvider, PropertyRow, Result, Target, Widget,
};
use sb_scripts::tae::{self, EventGroup, TaeFormat};
use sb_settings::Localization;

use super::grid::Grid;
use super::{parameters, raw, typed, view_of};
use crate::tae_data::{Animation, Event, GroupLookup, TimeActAssets, TimeActBanks, TimeActDef};
use crate::tae_edit::actions::EditEvents;
use crate::tae_edit::numbers::{end_text_at, frame_text_at, parse_time_at, FRAME_DURATION};
use crate::tae_edit::{value_text, words};

/// Events that are edited together.
pub(super) struct EventProvider;

const START: (&str, &str) = ("StartTime", "TAE_PropertiesWindow_Start_Time");
const END: (&str, &str) = ("EndTime", "TAE_PropertiesWindow_End_Time");
const UNK04: (&str, &str) = ("Unk04", "TAE_PropertiesWindow_Unk04");

fn first(target: &Target) -> Result<u32> {
    target.objects.first().copied().ok_or_else(|| AppError::invalid("There is no event"))
}

impl PropertyProvider for EventProvider {
    fn rows(&self, project: &Project, target: &Target, _: &[String]) -> Result<Vec<PropertyRow>> {
        let (source, entry, animation, event) = project.parts.get::<TimeActBanks>()?.find_event(first(target)?)?;
        let def = project.parts.get::<TimeActAssets>()?.def(&source.name).map(|def| &**def);
        let words = project.shared.get::<Localization>();
        let mut grid = Grid::new(project, &words, target);
        let (data, big_endian) = (&event.data, entry.big_endian());

        let frame = view_of(project, target)
            .ok()
            .and_then(|v| crate::viewport::timing(project, v, animation.uid))
            .map_or(FRAME_DURATION, |t| t.0);
        let vanilla = source.vanilla_animation(entry, animation);
        let diff = source.animation_diff(entry, animation);
        let matched = diff.as_ref().map(|diff| diff.events(animation, vanilla));
        let place = animation.event_index(event.uid).unwrap_or_default();
        let status = matched.map(|matched| matched.status(place));
        let other = matched.and_then(|matched| vanilla?.events.get((*matched.pairs.get(place)?)?.other));
        let details = match other.filter(|_| status == Some(VanillaStatus::Modified)) {
            Some(other) => details(&grid, def, data, other, big_endian, frame),
            None => Vec::new(),
        };
        grid.vanilla(source, status, &details);

        let text = Widget::Text { multiline: false };
        let to_end = grid.text("TAE_PropertiesWindow_Time_To_End");
        let times = [(START, frame_text_at(data.start_time, frame)), (END, end_text_at(data, &to_end, frame))];
        for ((path, label), time) in times {
            let row = PropertyRow::new(path, text.clone(), time);
            let help = grid.text("TAE_PropertiesWindow_Time_TT");
            grid.rows.push(PropertyRow { label: grid.text(label), help, ..row });
        }
        let row = grid.row(UNK04.0, UNK04.1, text, data.unk04.to_string());
        if grid.is_shown(&row.label, UNK04.0) {
            grid.rows.push(row);
        }
        let format = entry.time_act.as_ref().map(|time_act| time_act.data.format);
        // The type of a group's data is the same number in the formats that store it
        let has_data = !matches!(format, Some(TaeFormat::SOTFS | TaeFormat::DS3 | TaeFormat::SDT));
        group(&mut grid, animation, event, has_data, &project.parts.get::<TimeActAssets>()?.groups);
        if !parameters::add_rows(&mut grid, target, source, def, data, big_endian) {
            raw::add_rows(&mut grid, data, big_endian);
        }
        Ok(grid.rows)
    }

    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        let (path, text) = typed(edit)?;
        let (view, events) = (view_of(project, target)?, &target.objects[..]);
        if let Some(key) = path.strip_prefix(parameters::PREFIX) {
            return parameters::edit(project, view, events, key, text);
        }
        if let Some(offset) = path.strip_prefix(raw::PREFIX) {
            return raw::edit(project, view, events, offset, text);
        }
        let label = |key| words(project, key, &[]);
        let action = if path == UNK04.0 {
            let value = text.trim().parse().map_err(|_| {
                let message = "TAE_PropertiesWindow_TimeAct_Invalid_Value";
                AppError::invalid(words(project, message, &[&text, &label(UNK04.1)]))
            })?;
            EditEvents::unk04(project, view, events, value)?
        } else {
            let known = [START, END].into_iter().find(|(name, _)| *name == path);
            let (_, key) = known.ok_or_else(|| AppError::not_found(format!("There is no \"{path}\"")))?;
            let uid = project.parts.get::<TimeActBanks>()?.find_event(first(target)?)?.2.uid;
            let frame = crate::viewport::timing(project, view, uid).map_or(FRAME_DURATION, |t| t.0);
            let time = parse_time_at(text, frame).ok_or_else(|| {
                AppError::invalid(words(project, "TAE_PropertiesWindow_Invalid_Time", &[&text, &label(key)]))
            })?;
            let banks = project.parts.get::<TimeActBanks>()?;
            // Each keeps its own other end
            let times = events.iter().map(|uid| {
                let event = &banks.find_event(*uid)?.3.data;
                let is_start = path == START.0;
                Ok(if is_start { (*uid, time, event.end_time) } else { (*uid, event.start_time, time) })
            });
            EditEvents::times(project, view, &times.collect::<Result<Vec<_>>>()?)?
        };
        Ok(action.map(|action| Box::new(action) as Box<dyn Action>))
    }

    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>> {
        Ok(project.parts.get::<TimeActBanks>()?.doc_of(first(target)?).into_iter().collect())
    }

    /// `<source>/<type>/<parameter>`: the entries of an enum.
    fn options(&self, project: &Project, name: &str) -> Result<Vec<Choice>> {
        let mut parts = name.splitn(3, '/');
        let mut part = || parts.next().unwrap_or_default();
        let (source, event_type, key) = (part(), part(), part());
        let layout =
            project.parts.get::<TimeActAssets>()?.def(source).and_then(|def| def.event(event_type.parse().ok()?));
        let entries = layout.and_then(|layout| layout.parameters.get(key)?.enum_entries.as_ref());
        let entries = entries.ok_or_else(|| AppError::not_found(format!("There are no options \"{name}\"")))?;
        Ok(entries.keys().map(|entry| Choice { value: entry.clone(), label: entry.clone() }).collect())
    }
}

/// The group that the event is in. It is only shown: what the types and the data of groups mean isn't known well enough.
fn group(grid: &mut Grid, animation: &Animation, event: &Event, has_data: bool, groups: &GroupLookup) {
    // The older games have none
    if !animation.uses_groups(groups) {
        return;
    }
    let widget = Widget::Text { multiline: false };
    let key = "TAE_PropertiesWindow_Event_Group";
    let mut row = PropertyRow { read_only: true, ..grid.row("Group", key, widget, "") };
    match animation.group_index(event).map(|at| &animation.groups[at]) {
        None => {
            row.cells = vec![Cell::new(grid.text("TAE_PropertiesWindow_Event_Group_None"))];
            row.help = grid.text("TAE_PropertiesWindow_Event_Group_None_TT");
        }
        Some(group) => {
            let data = &group.data;
            let count = animation.events.iter().filter(|other| other.group == Some(group.uid)).count();
            let kind = if has_data { data.group_type } else { 0 };
            let value = grid.format("TAE_PropertiesWindow_Event_Group_Value", &[&data.group_type, &kind, &count]);
            row.cells = vec![Cell::new(value)];
            let name = match kind {
                EventGroup::CUTSCENE_ENTITY => "ApplyToSpecificCutsceneEntity".to_owned(),
                0 | 16 | 192 => format!("GroupData{kind}"),
                kind => kind.to_string(),
            };
            row.help += "\n";
            row.help += &grid.format("TAE_PropertiesWindow_Event_Group_Data_Type", &[&name]);
            if let Some(entity) = &data.cutscene_entity {
                let kind = format!("{:?}", entity.entity_type);
                row.help += "\n";
                row.help += &grid.format(
                    "TAE_PropertiesWindow_Event_Group_Cutscene",
                    &[&kind, &entity.entity_id_part1, &entity.entity_id_part2, &entity.area, &entity.block],
                );
            }
        }
    }
    grid.add(row);
}

/// What an event of the game has where this one has something else.
fn details(
    grid: &Grid,
    def: Option<&TimeActDef>,
    event: &tae::Event,
    vanilla: &tae::Event,
    big_endian: bool,
    frame: f32,
) -> Vec<String> {
    let mut all = Vec::new();
    let mut add = |name: &str, value: &str| all.push(grid.format("TAE_Vanilla_Detail_Value", &[&name, &value]));
    if vanilla.start_time != event.start_time {
        add(&grid.text(START.1), &frame_text_at(vanilla.start_time, frame));
    }
    if vanilla.end_time != event.end_time {
        add(&grid.text(END.1), &end_text_at(vanilla, &grid.text("TAE_PropertiesWindow_Time_To_End"), frame));
    }
    if vanilla.unk04 != event.unk04 {
        add("Unk04", &vanilla.unk04.to_string());
    }
    let (now, before) = (&event.parameter_bytes, &vanilla.parameter_bytes);
    let byte = |bytes: &[u8], at| bytes.get(at).copied().unwrap_or(0);
    let differing = (0..now.len().max(before.len())).filter(|at| byte(now, *at) != byte(before, *at)).count();
    if differing == 0 {
        return all;
    }
    let values = def.and_then(|def| Some((def.parameters(event, big_endian)?, def.parameters(vanilla, big_endian)?.1)));
    match values {
        Some(((layout, now), before)) => {
            let parameters = layout.parameters.iter().filter(|(_, parameter)| parameter.value_to_assert.is_none());
            for (key, parameter) in parameters {
                let (Some(now), Some(before)) = (now.get(key), before.get(key)) else { continue };
                let before = value_text(before);
                if value_text(now) != before {
                    add(&parameter.name, &before);
                }
            }
        }
        None => all.push(grid.format("TAE_Vanilla_Detail_Bytes", &[&differing])),
    }
    all
}
