use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use ed_param::assets::ParamAssets;
use ed_param::bank::ParamBanks;
use sb_contract::{Decoration, Project, PropertyEdit, PropertyRow, Result, Target, Widget};
use sb_core::props::{integer_range, rows_of, short_name, FieldOfRow, RowOptions, RowSearch};
use sb_core::reference_helpers::convert_to_i64;
use sb_fields::{Access, FieldDesc, FieldPath, FieldType, Object, Value};
use sb_maps::meta::{FieldMeta, MapData};
use sb_maps::query_core::value_text;
use sb_settings::settings::MapEditorSettings;
use sb_settings::{Localization, Settings};
use serde_json::json;

use super::links::Links;
use crate::actions::{rows as param_rows, Fields};
use crate::session::{EntityData, MapSession, MapViews};

/// The name of the generator with its location, among the descriptions of the fields.
const MERGED: &str = "GENERATOR_MERGED_PARAM";

/// What is known about the fields of an object.
pub(super) struct Known<'a> {
    data: Option<&'a MapData>,
    /// The types of the params that the columns are of, by their names. Only for an object of Dark Souls II, which is rows.
    params: HashMap<String, &'a str>,
    is_merged: bool,
}

impl<'a> Known<'a> {
    pub fn new(project: &'a Project, object: u32) -> Result<Self> {
        let map = project.parts.get::<MapSession>()?.map_of(object)?;
        let data = map.entity(object)?.data();
        let mut params = HashMap::new();
        if let (EntityData::Rows { .. }, Ok(banks)) = (data, project.parts.get::<ParamBanks>()) {
            for (doc, _) in param_rows::rows_of(data).filter_map(|row| banks.find(row)) {
                let param = doc.param();
                for field in param.columns().iter().filter_map(|column| param.field(column)) {
                    params
                        .entry(field.internal_name.clone())
                        .or_insert(param.param_type.as_deref().unwrap_or_default());
                }
            }
        }
        let is_merged = matches!(data, EntityData::Rows { location: Some(_), .. });
        Ok(Self { data: project.parts.get::<MapData>().ok(), params, is_merged })
    }

    pub fn field(&self, owner: &dyn Object, name: &str) -> Option<&'a FieldMeta> {
        let meta = &self.data?.meta;
        if self.params.is_empty() {
            return meta.field(&owner.object_type().name, name);
        }
        let own = self.params.get(name)?;
        let merged = self.is_merged.then(|| meta.param(MERGED).field(name)).flatten();
        merged.or_else(|| meta.param(own).field(name))
    }
}

/// What the rows get beside their values.
struct Dresser<'a> {
    settings: &'a MapEditorSettings,
    known: Known<'a>,
    annotations: Option<(&'a ParamAssets, String)>,
    links: Links<'a>,
    is_entry: bool,
    search: Option<RowSearch>,
    /// The paths of the rows that the search finds.
    found: RefCell<HashSet<String>>,
}

pub(super) fn rows(
    project: &Project,
    target: &Target,
    objects: &[Fields],
    open: &[String],
) -> Result<Vec<PropertyRow>> {
    let words = project.shared.get::<Localization>();
    let settings = project.shared.get::<Settings>();
    let first = target.objects[0];
    let map = project.parts.get::<MapSession>()?.map_of(first)?;
    // The view can have been closed
    let views = project.parts.get::<MapViews>()?;
    let view = target.view.and_then(|view| views.get(view).ok());
    let is_row = matches!(objects[0], Fields::Rows(_));
    let language = || settings.param_editor.ParamEditor_Annotation_Language.clone();
    let dresser = Dresser {
        settings: &settings.map_editor,
        known: Known::new(project, first)?,
        annotations: project.parts.get::<ParamAssets>().ok().filter(|_| is_row).map(|assets| (assets, language())),
        links: Links::new(project, &words, &settings.map_editor, map, &target.objects),
        is_entry: map.entity(first)?.entry().is_some(),
        search: view.and_then(|view| RowSearch::new(&view.page.properties.text, view.page.properties.exact)),
        found: RefCell::default(),
    };
    let others: Vec<_> = objects[1..].iter().map(Fields::get).collect();
    let rows = rows_of(
        objects[0].get(),
        &RowOptions {
            starts_open: true,
            others: &others,
            hidden: Some(&|owner, field| dresser.is_hidden(owner, field)),
            each: Some(&|of, row| dresser.dress(of, row)),
            ..RowOptions::new(&words, open)
        },
    );
    Ok(match dresser.search {
        Some(_) => RowSearch::filter(rows, &dresser.found.borrow(), open),
        None => rows,
    })
}

impl Dresser<'_> {
    /// `DisplayProperty`
    fn is_hidden(&self, owner: &dyn Object, field: &FieldDesc) -> bool {
        let meta = self.known.field(owner, &field.name);
        if self.annotations.is_some() || !self.known.params.is_empty() {
            return meta.is_some_and(|meta| meta.is_padding) && !self.settings.MapEditor_Field_List_Display_Padding;
        }
        // An array that can't be replaced can still be changed
        let is_fixed = field.access != Access::ReadWrite && !matches!(field.ty, FieldType::Array(..));
        let is_unknown = || field.name.get(..3).is_some_and(|start| start.eq_ignore_ascii_case("unk"));
        is_fixed
            // It is above the fields, where a new one goes into the references
            || (self.is_entry && field.name == "Name" && owner.object_type().name.matches('+').count() == 2)
            || meta.is_some_and(|meta| meta.is_index || meta.is_hidden)
            || (is_unknown() && !self.settings.MapEditor_Properties_Display_Unknown_Properties)
    }

    fn dress(&self, of: &FieldOfRow, row: &mut PropertyRow) {
        let meta = self.known.field(of.owner, &of.field.name);
        let annotation = self.annotations.as_ref().and_then(|(assets, language)| {
            let param = self.known.params.get(&*of.field.name)?;
            assets.annotation(param, &of.field.name, language)
        });
        let own = &*of.field.name;
        let other = match annotation {
            Some(annotation) => Some(&annotation.name),
            None => meta.and_then(|meta| meta.alt_name.as_ref()),
        };
        let other = other.filter(|name| !name.is_empty() && self.settings.MapEditor_Properties_Enable_Commmunity_Names);
        let name = other.map_or(own, String::as_str);
        let is_array = meta.is_some_and(|meta| meta.is_array) && other.is_some();
        row.label = match (of.index, of.value) {
            (None, _) => name.to_owned(),
            (Some(index), Some(_)) if !is_array => format!("{name}[{index}]"),
            (Some(index), _) => format!("{name}: {index}"),
        };
        row.help = match annotation {
            Some(annotation) => annotation.description.clone(),
            None => meta.map(|meta| meta.wiki.clone()).unwrap_or_default(),
        };
        show_as(of, meta, row);
        self.links.add(of, meta, row);
        self.about(of, meta, row);
        if self.search.as_ref().is_some_and(|search| search.finds(of, row)) {
            self.found.borrow_mut().insert(row.path.clone());
        }
    }

    /// What the menu of the row needs. It shows nothing itself.
    fn about(&self, of: &FieldOfRow, meta: Option<&FieldMeta>, row: &mut PropertyRow) {
        let ty = of.ty.required();
        let saved = match meta {
            Some(meta) if meta.is_position => Some("Position"),
            Some(meta) if meta.is_rotation => Some("Rotation"),
            Some(meta) if meta.is_scale => Some("Scale"),
            _ => None,
        };
        let about = self.settings.MapEditor_Properties_Display_Property_Attributes.then(|| match integer_range(ty) {
            Some((min, max)) => format!("{}: {ty} ({min} – {max})", of.field.name),
            None => format!("{}: {ty}", of.field.name),
        });
        // What the tool Search would look for
        let field = match of.index {
            Some(index) => format!("{}[{index}]", of.field.name),
            None => of.field.name.to_string(),
        };
        let value = of.value.filter(|value| !matches!(value, Value::Object(_) | Value::Array(_))).map(value_text);
        let data = json!({
            "name": of.field.name, "type": ty.to_string(), "saved": saved, "about": about, "field": field, "value": value,
        });
        row.decorations.push(Decoration::Custom { name: "map/field".to_owned(), data });
        if let (FieldType::AnyOf(_, types), None) = (ty, of.index) {
            let types: Vec<_> = types.iter().map(|ty| short_name(&ty.name)).collect();
            row.decorations.push(Decoration::Custom { name: "map/type".to_owned(), data: json!(types) });
        }
    }
}

/// A checkbox for a number that is one or the other.
fn show_as(of: &FieldOfRow, meta: Option<&FieldMeta>, row: &mut PropertyRow) {
    if !meta.is_some_and(|meta| meta.is_bool) || !matches!(row.widget, Widget::Number { .. }) {
        return;
    }
    // Other numbers are true in the game too, but a checkbox would hide them
    let text = match of.value.and_then(convert_to_i64) {
        Some(0) => "False",
        Some(1) => "True",
        _ => return,
    };
    row.widget = Widget::Bool;
    row.cells[0].text = vec![text.to_owned()];
}

/// The edit of a checkbox as the number that the field has.
pub(super) fn with_number<'a>(fields: &dyn Object, edit: &'a PropertyEdit) -> Result<Cow<'a, PropertyEdit>> {
    let PropertyEdit::Set { path, text } = edit else { return Ok(Cow::Borrowed(edit)) };
    let number = match text.as_slice() {
        [Some(text)] if text == "True" => "1",
        [Some(text)] if text == "False" => "0",
        _ => return Ok(Cow::Borrowed(edit)),
    };
    let value = path.parse::<FieldPath>()?.get(fields);
    if !matches!(value, Ok(Value::I8(_) | Value::U8(_) | Value::I16(_) | Value::U16(_) | Value::I32(_) | Value::U32(_)))
    {
        return Ok(Cow::Borrowed(edit));
    }
    Ok(Cow::Owned(PropertyEdit::Set { path: path.clone(), text: vec![Some(number.to_owned())] }))
}
