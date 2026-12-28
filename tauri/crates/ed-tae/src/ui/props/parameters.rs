//! The parameters of an event with a layout, and what their values refer to.

use sb_contract::props::Options;
use sb_contract::{Action, AppError, Decoration, Project, PropertyEdit, PropertyRow, Result, Target, Widget};
use sb_core::reference_helpers::{self, Link, ParamLink};
use sb_fields::Value;
use sb_project::project_model::AliasType;
use sb_scripts::tae::{Event, ParamType, ParamValue, ParameterTemplate};
use sb_settings::settings::TimeActFieldNameMode;
use sb_settings::Settings;
use serde_json::json;

use super::grid::Grid;
use super::{behavior, view_of};
use crate::tae_data::{FieldMeta, TimeActAssets, TimeActBanks, TimeActDef, TimeActSource};
use crate::tae_edit::actions::EditEvents;
use crate::tae_edit::{history, same_value, words};

pub(super) const PREFIX: &str = "Parameters/";

/// As the grid's helpers have values. `None` for what refers to nothing.
fn value_of(value: &ParamValue) -> Option<Value> {
    Some(match value {
        ParamValue::U8(value) => Value::U8(*value),
        ParamValue::S8(value) => Value::I8(*value),
        ParamValue::U16(value) => Value::U16(*value),
        ParamValue::S16(value) => Value::I16(*value),
        ParamValue::U32(value) => Value::U32(*value),
        ParamValue::S32(value) => Value::I32(*value),
        ParamValue::U64(value) => Value::U64(*value),
        ParamValue::S64(value) => Value::I64(*value),
        ParamValue::F32(value) => Value::F32(*value),
        ParamValue::F64(value) => Value::F64(*value),
        ParamValue::B(value) => Value::Bool(*value),
        ParamValue::F32Grad(_) | ParamValue::Aob(_) => return None,
    })
}

/// `None` when it isn't a whole number.
fn whole(value: &ParamValue) -> Option<i64> {
    match value {
        ParamValue::F32(_) | ParamValue::F64(_) | ParamValue::B(_) => None,
        value => reference_helpers::convert_to_i64(&value_of(value)?),
    }
}

/// As C# prints it: `u8`.
fn type_name(param_type: ParamType) -> String {
    format!("{param_type:?}").to_lowercase()
}

/// A number that is only ever 0 or 1 is ticked too.
fn is_ticked(parameter: &ParameterTemplate, meta: Option<&FieldMeta>, value: &ParamValue) -> Option<bool> {
    match value {
        _ if parameter.enum_entries.is_some() => None,
        ParamValue::B(value) => Some(*value),
        value => whole(value).filter(|_| meta.is_some_and(|meta| meta.is_bool)).map(|value| value != 0),
    }
}

/// False when the event has no layout that fits.
pub(super) fn add_rows(
    grid: &mut Grid,
    target: &Target,
    source: &TimeActSource,
    def: Option<&TimeActDef>,
    event: &Event,
    big_endian: bool,
) -> bool {
    let Some((def, (layout, values))) = def.and_then(|def| Some((def, def.parameters(event, big_endian)?))) else {
        return false;
    };
    let settings = grid.project.shared.get::<Settings>();
    let mode = settings.time_act_editor.TimeActEditor_Field_Name_Mode;
    for (key, parameter) in &layout.parameters {
        // What always has the same value isn't one as such, and is written by the layout
        let Some(value) = values.get(key).filter(|_| parameter.value_to_assert.is_none()) else { continue };
        let meta = def.field(event.event_type, &parameter.name);
        let is_obsolete = meta.is_some_and(|meta| meta.obsolete);
        if is_obsolete && settings.time_act_editor.TimeActEditor_Hide_Obsolete_Fields {
            continue;
        }
        let annotation = def.annotation(event.event_type, &parameter.name);
        // Both names count, whichever is shown
        if !grid.is_shown(&parameter.name, annotation.map_or("", |annotation| &annotation.name)) {
            continue;
        }

        let mut help = Vec::new();
        if let Some(annotation) = annotation.filter(|annotation| !annotation.name.is_empty()) {
            help.push(match mode {
                TimeActFieldNameMode::Annotation => {
                    grid.format("TAE_PropertiesWindow_Field_Internal_Name", &[&parameter.name])
                }
                _ => grid.format("TAE_PropertiesWindow_Field_Annotation_Name", &[&annotation.name]),
            });
        }
        help.push(type_name(parameter.param_type));
        if is_obsolete {
            help.push(grid.text("TAE_PropertiesWindow_Field_Obsolete"));
        }
        if let Some(annotation) = annotation.filter(|annotation| !annotation.description.is_empty()) {
            help.push(annotation.description.clone());
        }
        let default = meta.map(|meta| meta.default_value.as_str()).filter(|default| !default.is_empty());
        if let Some(default) = default {
            help.push(grid.format("TAE_PropertiesWindow_Field_Default", &[&default]));
        }

        let ticked = is_ticked(parameter, meta, value);
        let widget = match ticked {
            Some(_) => Widget::Bool,
            None if parameter.enum_entries.is_some() => {
                Widget::Enum { options: Options::Named(format!("{}/{}/{key}", source.name, event.event_type)) }
            }
            None => Widget::Text { multiline: false },
        };
        let text = match ticked {
            Some(ticked) => if ticked { "True" } else { "False" }.to_owned(),
            None => parameter.format_value(value),
        };
        let mut row = PropertyRow {
            path: format!("{PREFIX}{key}"),
            label: def.display_name(event.event_type, &parameter.name, mode).to_owned(),
            help: help.join("\n"),
            ..PropertyRow::new(&parameter.name, widget, text)
        };
        if let Some(meta) = meta {
            let weapon = if meta.behavior_ref.is_empty() {
                None
            } else {
                let number = |key: &str| values.get(key).and_then(whole).and_then(|i| i32::try_from(i).ok());
                let hand = crate::playback::behavior::source_hand(number("PCBehaviorType"), number("Source"));
                view_of(grid.project, target)
                    .ok()
                    .and_then(|view| crate::viewport::weapon(grid.project, view, &source.name, hand))
            };
            refer(grid, &mut row, source, meta, value, weapon);
        }
        if let Some(default) = default {
            row.decorations.push(reset(grid, target, &row.path, parameter, value, default));
        }
        grid.rows.push(row);
        if meta.is_some_and(|meta| meta.separator) {
            grid.rows.push(PropertyRow {
                label: String::new(),
                read_only: true,
                ..PropertyRow::new(format!("{PREFIX}{key}/line"), Widget::Group, "")
            });
        }
    }
    true
}

/// The entry of the menu that puts a value back to the one it usually has.
fn reset(
    grid: &Grid,
    target: &Target,
    path: &str,
    parameter: &ParameterTemplate,
    value: &ParamValue,
    default: &str,
) -> Decoration {
    let label = grid.format("TAE_PropertiesWindow_Field_Reset_To_Default", &[&default]);
    let Ok(usual) = parameter.parse_value(default) else {
        let kind = type_name(parameter.param_type);
        let tip = grid.format("TAE_PropertiesWindow_Field_Invalid_Default", &[&default, &kind]);
        return Decoration::Menu { label, tip: Some(tip), command: None };
    };
    if same_value(&usual, value) {
        return Decoration::Menu { label, tip: None, command: None };
    }
    let view = view_of(grid.project, target).unwrap_or(0);
    let edit = PropertyEdit::Set { path: path.to_owned(), text: vec![Some(default.to_owned())] };
    let args = json!({ "target": target, "history": history(view), "edit": edit });
    Decoration::Action { label, tip: None, command: "props/edit".to_owned(), args }
}

/// What the value leads to, by the metadata of the parameter.
fn refer(
    grid: &Grid,
    row: &mut PropertyRow,
    source: &TimeActSource,
    meta: &FieldMeta,
    value: &ParamValue,
    weapon: Option<i32>,
) {
    let settings = grid.project.shared.get::<Settings>();
    let Some(plain) = value_of(value) else { return };
    let whole = whole(value);
    if !meta.param_ref.is_empty() {
        // Not every game has every param
        let banks = grid.project.parts.get::<ed_param::bank::ParamBanks>().ok();
        let is_there = |name: &&str| banks.is_some_and(|banks| banks.primary.get(name).is_some());
        let link = |name: &str| ParamLink { param: name.to_owned(), offset: 0, active: true };
        let params: Vec<_> = meta.param_ref.split(',').filter(is_there).map(link).collect();
        if !params.is_empty() {
            reference_helpers::add(grid.project, row, &Link::Param { params }, &plain);
        }
    }
    let is_behavior = !meta.behavior_ref.is_empty();
    if let Some(judge) =
        whole.filter(|_| is_behavior && settings.param_editor.ParamEditor_Field_List_Display_References)
    {
        let is_common = meta.behavior_ref.eq_ignore_ascii_case("Common");
        row.decorations.extend(behavior::decorations(grid, &source.name, judge, is_common, weapon));
    }
    if !settings.param_editor.ParamEditor_Field_List_Display_Enums {
        return;
    }
    if !meta.project_enum.is_empty() {
        reference_helpers::add(grid.project, row, &Link::Enum { name: meta.project_enum.clone() }, &plain);
    }
    if let Some(aliases) = behavior::alias_type(&meta.alias).filter(|_| whole.is_some()) {
        let link = match aliases {
            AliasType::Particles => Link::Effect,
            AliasType::Sounds => Link::Sound { letter: None },
            AliasType::Animations => {
                Link::Animation { character: Some(source.name.clone()), is_short: source.rules.is_early() }
            }
            aliases => Link::Alias { aliases },
        };
        reference_helpers::add(grid.project, row, &link, &plain);
    }
}

/// Sets a parameter of all events that have it. The text is read as the first event has it.
pub(super) fn edit(
    project: &Project,
    view: u32,
    events: &[u32],
    key: &str,
    text: &str,
) -> Result<Option<Box<dyn Action>>> {
    let first = events.first().ok_or_else(|| AppError::invalid("An edit needs an event"))?;
    let (source, entry, _, event) = project.parts.get::<TimeActBanks>()?.find_event(*first)?;
    let def = project.parts.get::<TimeActAssets>()?.def(&source.name);
    let missing = || AppError::not_found(format!("The event has no \"{key}\""));
    let def = def.ok_or_else(missing)?;
    let (layout, values) = def.parameters(&event.data, entry.big_endian()).ok_or_else(missing)?;
    let (parameter, value) = layout.parameters.get(key).zip(values.get(key)).ok_or_else(missing)?;
    let meta = def.field(event.data.event_type, &parameter.name);
    let text = match (is_ticked(parameter, meta, value), value) {
        (Some(_), value) if !matches!(value, ParamValue::B(_)) => match text {
            "True" => "1",
            "False" => "0",
            text => text,
        },
        _ => text,
    };
    let value = parameter.parse_value(text).map_err(|_| {
        let kind = type_name(parameter.param_type);
        AppError::invalid(words(project, "TAE_PropertiesWindow_Invalid_Value", &[&text, &kind]))
    })?;
    let action = EditEvents::parameter(project, view, events, key, &value)?;
    Ok(action.map(|action| Box::new(action) as Box<dyn Action>))
}
