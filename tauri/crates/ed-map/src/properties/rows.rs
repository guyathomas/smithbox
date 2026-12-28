use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use ed_param::assets::ParamAssets;
use ed_param::bank::ParamBanks;
use sb_contract::props::{Choice, Options};
use sb_contract::{AppError, Decoration, Project, PropertyEdit, PropertyRow, Result, Target, Widget};
use sb_core::props::{rows_of, FieldOfRow, PropertySearch, RowOptions};
use sb_core::reference_helpers::{convert_to_i64, decorations, Link, ParamLink};
use sb_fields::{Access, FieldDesc, FieldPath, FieldType, Node, Object, Step};
use sb_maps::meta::{FieldMeta, MapData, MapMeta};
use sb_project::project_model::AliasType;
use sb_settings::{Localization, Settings};
use serde_json::json;

use crate::check_search::vanilla_differences;
use crate::entities::Role;
use crate::session::{EntityData, MapSession, MapViews};

struct Metadata<'a> {
    meta: &'a MapMeta,
    sources: HashMap<String, &'a str>,
    merged: bool,
}

impl<'a> Metadata<'a> {
    /// Generator and location columns share a grid. The location wins if both rows define the same field.
    fn new(project: &'a Project, meta: &'a MapMeta, data: &EntityData) -> Self {
        let mut sources = HashMap::new();
        if let (EntityData::Rows { .. }, Ok(banks)) = (data, project.parts.get::<ParamBanks>()) {
            for (doc, _) in crate::actions::rows::rows_of(data).filter_map(|row| banks.find(row)) {
                let param = doc.param();
                for field in param.columns().iter().filter_map(|column| param.field(column)) {
                    sources
                        .entry(field.internal_name.clone())
                        .or_insert(param.param_type.as_deref().unwrap_or_default());
                }
            }
        }
        Self { meta, sources, merged: matches!(data, EntityData::Rows { location: Some(_), .. }) }
    }

    fn field(&self, owner: &dyn Object, field: &str) -> Option<&'a FieldMeta> {
        if self.sources.is_empty() {
            return self.meta.field(&owner.object_type().name, field);
        }
        let source = self.sources.get(field)?;
        let merged = self.merged.then(|| self.meta.param("GENERATOR_MERGED_PARAM").field(field)).flatten();
        merged.or_else(|| self.meta.param(source).field(field))
    }
}

pub(super) fn rows(
    project: &Project,
    target: &Target,
    objects: &[&dyn Object],
    open: &[String],
) -> Result<Vec<PropertyRow>> {
    let words = project.shared.get::<Localization>();
    let settings = project.shared.get::<Settings>();
    let language = &settings.param_editor.ParamEditor_Annotation_Language;
    let settings = &settings.map_editor;
    let data = project.parts.get::<MapData>()?;
    let id = target.objects[0];
    let map = project.parts.get::<MapSession>()?.map_of(id)?;
    let entity = map.entity(id)?;
    let known = Metadata::new(project, &data.meta, entity.data());
    let annotations = project.parts.get::<ParamAssets>().ok();
    let enemy = entity.role().is_some_and(Role::is_character);
    let view = target.view.map(|v| project.parts.get::<MapViews>()?.get(v)).transpose()?;
    let search = view.and_then(|view| {
        let s = &view.page.properties;
        PropertySearch::new(&s.text, s.exact)
    });
    let found = RefCell::new(HashSet::new());
    let changed: HashSet<_> = vanilla_differences(project, id)?.into_iter().map(|d| d.path.to_string()).collect();
    let links = super::links::Links::of(project, map, target)?;
    let hidden = |owner: &dyn Object, field: &FieldDesc| {
        let meta = known.field(owner, &field.name);
        (entity.entry().is_some() && owner.object_type() == objects[0].object_type() && field.name == "Name")
            || meta.is_some_and(|m| m.is_hidden || m.is_index)
            || (!settings.MapEditor_Field_List_Display_Padding && meta.is_some_and(|m| m.is_padding))
            || (field.access != Access::ReadWrite
                && !matches!(field.ty.required(), FieldType::Array(..) | FieldType::List(_)))
            || (!settings.MapEditor_Properties_Display_Unknown_Properties
                && (field.name.get(..3).is_some_and(|s| s.eq_ignore_ascii_case("unk"))
                    || meta.is_some_and(|m| m.is_unknown)))
    };
    let decorate = |of: &FieldOfRow, row: &mut PropertyRow| {
        let meta = known.field(of.owner, &of.field.name);
        let annotation =
            known.sources.get(&*of.field.name).and_then(|ty| annotations?.annotation(ty, &of.field.name, language));
        let other = annotation
            .map(|a| a.name.as_str())
            .filter(|name| !name.is_empty())
            .or_else(|| meta.and_then(|m| m.alt_name.as_deref()));
        if let Some(name) = other.filter(|_| settings.MapEditor_Properties_Enable_Commmunity_Names) {
            row.label = match of.index {
                Some(i) => format!("{name}[{i}]"),
                None => name.to_owned(),
            };
        }
        if let Some(help) =
            annotation.map(|a| &a.description).filter(|text| !text.is_empty()).or_else(|| meta.map(|m| &m.wiki))
        {
            row.help.clone_from(help);
        }
        if let Some(meta) = meta {
            if let Some(value) = of.value {
                if meta.is_bool && matches!(row.widget, Widget::Number { .. }) {
                    // A checkbox would hide any other number already stored in the file.
                    if let Some(flag @ (0 | 1)) = convert_to_i64(value) {
                        row.widget = Widget::Bool;
                        row.cells[0].text = vec![if flag == 1 { "True" } else { "False" }.to_owned()];
                    }
                }
                if meta.is_model {
                    links.model(row, of);
                }
                references(project, map.name(), of, meta, row, &links);
                if let Some(options) = &meta.own_enum {
                    let choices = options
                        .options
                        .iter()
                        .map(|(value, label)| Choice { value: value.clone(), label: label.clone() });
                    row.widget = Widget::Enum { options: Options::Inline(choices.collect()) };
                }
                if meta.has_spawn_states {
                    let id = sb_fields::get(of.owner, "ID").ok().and_then(|v| i32::try_from(v.as_integer()?).ok());
                    if let Some(states) = id.and_then(|id| data.spawn_states_of(id)) {
                        let choices =
                            states.states.iter().map(|s| Choice { value: s.value.clone(), label: s.name.clone() });
                        row.widget = Widget::Enum { options: Options::Inline(choices.collect()) };
                    }
                }
            }
        }
        if settings.MapEditor_Properties_Display_Property_Attributes {
            for attribute in of.field.attributes.iter() {
                let args = attribute.args.iter().map(|(k, v)| format!("{k} = {v}")).collect::<Vec<_>>().join(", ");
                row.decorations.push(Decoration::Hint {
                    text: attribute.name.to_string(),
                    tip: (!args.is_empty()).then_some(args),
                });
            }
        }
        if meta.is_none() {
            links.msb(row, of);
        }
        links.effects(row, of);
        super::masks::decorate(project, target, row);
        row.read_only |= enemy && (of.field.name == "Scale" || meta.is_some_and(|m| m.is_scale));
        row.cells[0].differs |= changed.contains(&row.path);
        row.decorations.push(Decoration::Custom {name: "map/field".to_owned(), data: json!({
            "type": of.ty.required().to_string(),
            "shown": settings.MapEditor_Properties_Display_Property_Attributes,
            "transform": matches!(&*of.field.name, "Position"|"Rotation"|"Scale") || meta.is_some_and(|m| m.is_position || m.is_rotation || m.is_scale)
        })});
        if search.as_ref().is_some_and(|search| search.finds_with_name(of, row, other)) {
            found.borrow_mut().insert(row.path.clone());
        }
    };
    let rows = rows_of(
        objects[0],
        &RowOptions {
            starts_open: true,
            others: &objects[1..],
            hidden: Some(&hidden),
            each: Some(&decorate),
            ..RowOptions::new(&words, open)
        },
    );
    Ok(if search.is_some() { PropertySearch::filter(rows, &found.borrow(), open) } else { rows })
}

fn references(
    project: &Project,
    map: &str,
    of: &FieldOfRow,
    meta: &FieldMeta,
    row: &mut PropertyRow,
    links: &super::links::Links<'_>,
) {
    let Some(value) = of.value else { return };
    let mut add = |link| row.decorations.extend(decorations(project, &link, value));
    if !meta.param_refs.is_empty() {
        let params = meta.params(map).into_iter().enumerate().map(|(index, param)| {
            let link = meta.param_refs.get(index).unwrap_or(&meta.param_refs[0]);
            let active = link.condition.as_ref().is_none_or(|(field, expected)| {
                sb_fields::get(of.owner, field).is_ok_and(|other| other.as_integer() == Some(i128::from(*expected)))
            });
            ParamLink { param, offset: link.offset, active }
        });
        add(Link::Param { params: params.collect() });
    }
    match meta.esd_ref.as_deref() {
        Some("Talk") => add(Link::TalkScript { map: Some(map.to_owned()) }),
        Some("MapGimmickParam") => add(Link::MapGimmick),
        _ => {}
    }
    links.texts(row, of, meta);
    links.msb(row, of);
    let mut add = |link| row.decorations.extend(decorations(project, &link, value));
    if let Some(name) = meta.enum_name.as_ref().filter(|_| meta.own_enum.is_none()) {
        add(Link::Enum { name: name.clone() });
    }
    if meta.particle_alias {
        add(Link::Effect)
    }
    if meta.sound_alias {
        add(Link::Sound { letter: None })
    }
    if meta.flag_alias {
        add(Link::Alias { aliases: AliasType::EventFlags })
    }
    if meta.talk_alias && meta.esd_ref.is_none() {
        add(Link::Alias { aliases: AliasType::TalkScripts })
    }
}

/// Numeric fields marked IsBool have a check box, but the file stores an integer.
pub(super) fn checked_edit(
    project: &Project,
    id: u32,
    object: &dyn Object,
    edit: &PropertyEdit,
) -> Result<PropertyEdit> {
    let path: FieldPath = edit.path().parse()?;
    let entity = project.parts.get::<MapSession>()?.entity(id)?;
    let known = Metadata::new(project, &project.parts.get::<MapData>()?.meta, entity.data());
    if let Some(Step::Field(name)) = path.steps().first() {
        if name == "Name" && entity.entry().is_some() {
            return Err(AppError::invalid("Use Rename to change a map entry name"));
        }
        if entity.role().is_some_and(Role::is_character)
            && (name == "Scale" || known.field(object, name).is_some_and(|m| m.is_scale))
        {
            return Err(AppError::invalid("The scale of an enemy is fixed"));
        }
    }
    let mut edit = edit.clone();
    let Some(i) = path.steps().iter().rposition(|s| matches!(s, Step::Field(_))) else { return Ok(edit) };
    let Step::Field(field) = &path.steps()[i] else { unreachable!() };
    let Some(Node::Object(owner)) = FieldPath::from(path.steps()[..i].to_vec()).node(object) else { return Ok(edit) };
    let meta = known.field(owner, field);
    if entity.role().is_some_and(Role::is_character) && (field == "Scale" || meta.is_some_and(|m| m.is_scale)) {
        return Err(AppError::invalid("The scale of an enemy is fixed"));
    }
    if meta.is_some_and(|m| m.is_bool) && path.get(object)?.as_integer().is_some() {
        if let PropertyEdit::Set { text, .. } = &mut edit {
            if let [Some(value)] = &mut text[..] {
                if value.eq_ignore_ascii_case("true") {
                    *value = "1".to_owned()
                } else if value.eq_ignore_ascii_case("false") {
                    *value = "0".to_owned()
                }
            }
        }
    }
    Ok(edit)
}
