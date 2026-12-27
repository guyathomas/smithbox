//! What the values of the fields stand for (`MapEditorDecorations`).

use ed_text::text_core::{find_text, language_name};
use sb_contract::props::{Choice, Options};
use sb_contract::{Decoration, Project, PropertyRow, Widget};
use sb_core::props::FieldOfRow;
use sb_core::reference_helpers::{self, convert_to_i64, parse_i32, Link, ParamLink};
use sb_fields::{FieldDesc, Value};
use sb_maps::meta::{FieldMeta, MapData};
use sb_maps::read::entity_id;
use sb_project::project_model::AliasType;
use sb_settings::settings::MapEditorSettings;
use sb_settings::Localization;
use serde_json::json;

use super::{asset_masks, effects};
use crate::actions::{atlas_entries, rows};
use crate::entities::{own_field, Places, Role, Scope, Targets};
use crate::session::{EntityData, EntityKind, OpenMap};

/// What the values of an object refer to. With several objects it is what those of the first one do.
pub(super) struct Links<'a> {
    pub project: &'a Project,
    pub words: &'a Localization,
    settings: &'a MapEditorSettings,
    pub map: &'a OpenMap,
    data: Option<&'a MapData>,
    pub object: u32,
    objects: &'a [u32],
    /// References are only looked up when all objects are in one map.
    in_one_map: bool,
}

impl<'a> Links<'a> {
    pub fn new(
        project: &'a Project,
        words: &'a Localization,
        settings: &'a MapEditorSettings,
        map: &'a OpenMap,
        objects: &'a [u32],
    ) -> Self {
        Self {
            project,
            words,
            settings,
            map,
            data: project.parts.get::<MapData>().ok(),
            object: objects[0],
            objects,
            in_one_map: objects.iter().all(|object| map.entity(*object).is_ok()),
        }
    }

    pub fn add(&self, of: &FieldOfRow, meta: Option<&FieldMeta>, row: &mut PropertyRow) {
        let Some(value) = of.value else { return };
        if let Some(meta) = meta {
            if meta.is_model {
                self.model(value, row);
            }
            self.params(meta, value, row);
            if let Some(kind) = &meta.esd_ref {
                let link = match kind.as_str() {
                    "MapGimmickParam" => Link::MapGimmick,
                    _ => Link::TalkScript { map: Some(self.map.name().to_owned()) },
                };
                reference_helpers::add(self.project, row, &link, value);
            }
            self.texts(meta, value, row);
        }
        self.object_named(of.field, value, row);
        self.region_with_id(of.field, value, row);
        if let Some(meta) = meta {
            self.names(meta, value, row);
        }
        effects::add(self, &of.field.name, value, row);
        if of.field.attribute("EldenRingAssetMask").is_some() {
            if let (Some(data), Some(model)) = (self.data, self.model_name()) {
                row.decorations.extend(asset_masks::decoration(data, &model, value));
            }
        }
    }

    fn params(&self, meta: &FieldMeta, value: &Value, row: &mut PropertyRow) {
        let params = meta.params(self.map.name());
        if params.is_empty() {
            return;
        }
        let params = params.into_iter().map(|param| ParamLink { param, offset: 0, active: true }).collect();
        reference_helpers::add(self.project, row, &Link::Param { params }, value);
    }

    fn texts(&self, meta: &FieldMeta, value: &Value, row: &mut PropertyRow) {
        if meta.fmg_refs.is_empty() {
            return;
        }
        let names: Vec<_> = meta.fmg_refs.iter().map(|link| link.name.as_str()).collect();
        row.decorations.push(Decoration::Label { text: format!("[{}]", names.join(", ")), active: true });
        let Some(id) = parse_i32(value) else { return };
        for found in names.iter().filter_map(|name| find_text(self.project, name, id, 0)) {
            let language = language_name(found.container.language);
            let command =
                format!("text/select/{language}/{}/{}/{}", found.container.file.name, found.fmg.name, found.id());
            let text = found.text().map(str::trim_start).filter(|text| !text.is_empty());
            let none = || self.words.get("PARAM_FieldDecorator_FmgRef_Null").to_owned();
            row.decorations.push(Decoration::reference(text.map_or_else(none, str::to_owned), command));
        }
    }

    /// `MsbReferenceRow`
    fn object_named(&self, field: &FieldDesc, value: &Value, row: &mut PropertyRow) {
        let Some(scope) = Scope::of(field) else { return };
        let Some(name) = value.as_str().filter(|name| !name.is_empty()) else { return };
        self.label_of(field, "MSBReference", row);
        if !self.in_one_map {
            return;
        }
        match Targets::of(self.map).find(&scope, name) {
            Some(target) => self.object(target, row),
            None => self.warn(self.words.get("MAP_Properties_No_Such_Object"), row),
        }
    }

    /// `MsbRegionIdReferenceRow`
    fn region_with_id(&self, field: &FieldDesc, value: &Value, row: &mut PropertyRow) {
        const ATTRIBUTE: &str = "MSBRegionIDReference";
        let Some(ty) = field.attribute(ATTRIBUTE).and_then(|attribute| attribute.arg("ReferenceType")) else { return };
        let Some(id) = convert_to_i64(value) else { return };
        let kind = ty.rsplit('+').next().unwrap_or(ty);
        self.label_of(field, ATTRIBUTE, row);
        if !self.in_one_map {
            return;
        }
        let has_id = |region: &u32| {
            let own = || self.map.value(*region, "RegionID").ok().as_ref().and_then(convert_to_i64);
            self.map.type_name(*region).is_ok_and(|name| name == kind) && own() == Some(id)
        };
        let found: Vec<_> = self.map.of_kind(EntityKind::Region).map(|(region, _)| region).filter(has_id).collect();
        match found.as_slice() {
            [] => self.warn(&self.words.format("MAP_Properties_No_Such_Region", &[&kind]), row),
            [first, others @ ..] => {
                self.object(*first, row);
                if !others.is_empty() {
                    self.warn(&self.words.format("MAP_Properties_Region_ID_Shared", &[&found.len()]), row);
                }
            }
        }
    }

    /// `<Part>`
    fn label_of(&self, field: &FieldDesc, attribute: &str, row: &mut PropertyRow) {
        let ty = field.attribute(attribute).and_then(|attribute| attribute.arg("ReferenceType")).unwrap_or_default();
        let name = ty.rsplit(['+', '.']).next().unwrap_or(ty);
        row.decorations.push(Decoration::Label { text: format!("<{name}>"), active: true });
    }

    pub fn warn(&self, text: &str, row: &mut PropertyRow) {
        row.decorations.push(Decoration::Warning { text: text.to_owned(), tip: None });
    }

    /// A link to another object of the map. The settings say what of it is shown.
    fn object(&self, target: u32, row: &mut PropertyRow) {
        let places = Places::of(self.project, self.map);
        let name = places.shown_name(target);
        let id = self.map.fields(target).and_then(entity_id);
        let mut shown = Vec::new();
        if self.settings.MapEditor_Properties_Display_Reference_Name {
            shown.push(name.clone());
        }
        if let Some(id) = id.filter(|_| self.settings.MapEditor_Properties_Display_Reference_Entity_ID) {
            shown.push(id.to_string());
        }
        if self.settings.MapEditor_Properties_Display_Reference_Alias {
            shown.extend(places.alias(self.project, target));
        }
        // There would be nothing to click on
        let text = if shown.is_empty() { name.clone() } else { shown.join(" - ") };
        let tip = match id {
            Some(id) => self.words.format("MAP_Properties_Reference_TT", &[&name, &id]),
            None => name.clone(),
        };
        let Ok(entity) = self.map.entity(target) else { return };
        let command = format!("map/select/{}/{}/{:?}", self.map.name(), self.map.name_of(target), entity.kind());
        row.decorations.push(Decoration::Reference { text, tip: Some(tip), command: Some(command), new_view: None });
    }

    /// Enums, aliases and the states of enemies.
    fn names(&self, meta: &FieldMeta, value: &Value, row: &mut PropertyRow) {
        if let Some(own) = &meta.own_enum {
            pick(row, &own.name, own.options.iter().map(|(value, name)| (value.as_str(), name.as_str())));
        } else if let Some(name) = &meta.enum_name {
            reference_helpers::add(self.project, row, &Link::Enum { name: name.clone() }, value);
        }
        let alias = |aliases| Link::Alias { aliases };
        let link = match meta {
            // Of several the C# takes the last
            FieldMeta { talk_alias: true, .. } => Some(alias(AliasType::TalkScripts)),
            FieldMeta { sound_alias: true, .. } => Some(Link::Sound { letter: None }),
            FieldMeta { flag_alias: true, .. } => Some(alias(AliasType::EventFlags)),
            FieldMeta { particle_alias: true, .. } => Some(Link::Effect),
            _ => None,
        };
        if let Some(link) = link {
            reference_helpers::add(self.project, row, &link, value);
        }
        if meta.has_spawn_states {
            let id = self.row_id();
            let states = id.and_then(|id| self.data?.spawn_states_of(id));
            if let Some(states) = states {
                let label = self.words.get("MAP_Properties_Spawn_States");
                pick(row, label, states.states.iter().map(|state| (state.value.as_str(), state.name.as_str())));
            }
        }
    }

    /// The ID of the row that an object of Dark Souls II is.
    fn row_id(&self) -> Option<i32> {
        let data = self.map.entity(self.object).ok()?.data();
        let row = rows::rows_of(data).last().filter(|_| matches!(data, EntityData::Rows { .. }))?;
        let (doc, index) = self.project.parts.get::<ed_param::bank::ParamBanks>().ok()?.find(row)?;
        Some(doc.param().rows().get(index)?.id)
    }

    /// Of the first object.
    pub fn model_name(&self) -> Option<String> {
        let fields = self.map.fields(self.object)?;
        match fields.get_at(own_field(&fields.object_type(), "ModelName")?)? {
            Value::String(name) if !name.is_empty() => Some(name),
            _ => None,
        }
    }

    /// `ModelNameRow`: to the model in the Model Editor, and to the entries of the part in the light atlases.
    fn model(&self, value: &Value, row: &mut PropertyRow) {
        let Ok(entity) = self.map.entity(self.object) else { return };
        let Some(model) = value.as_str().filter(|model| !model.is_empty()) else { return };
        let map = self.map.name();
        let command = match entity.role() {
            Some(Role::Enemy | Role::DummyEnemy) => format!("model/load/{model}/Character"),
            Some(Role::Asset | Role::DummyAsset) => format!("model/load/{model}/Asset"),
            Some(Role::MapPiece) => {
                format!("model/load/{}/MapPiece/{map}/{model}", model.replace('m', &format!("{map}_")))
            }
            _ => return,
        };
        row.decorations.push(Decoration::Reference {
            text: self.words.get("MAP_Properties_Go_To_Model").to_owned(),
            tip: Some(self.words.get("MAP_Properties_Go_To_Model_TT").to_owned()),
            command: Some(command),
            new_view: None,
        });
        if self.objects.len() > 1 {
            return;
        }
        let entries = atlas_entries(self.map, &self.map.name_of(self.object));
        if entries.is_empty() {
            return;
        }
        let entry = |entry: &u32| {
            let material = self.map.value(*entry, "MaterialName").ok();
            let material = material.as_ref().and_then(Value::as_str).unwrap_or_default().to_owned();
            let file = self.map.entity(*entry).ok().and_then(|entry| entry.parent()).map(|file| self.map.name_of(file));
            json!({ "object": entry, "file": file, "material": material })
        };
        let data = json!(entries.iter().map(entry).collect::<Vec<_>>());
        row.decorations.push(Decoration::Custom { name: "map/light-atlas".to_owned(), data });
    }
}

/// A list of names beside the number.
fn pick<'n>(row: &mut PropertyRow, label: &str, options: impl Iterator<Item = (&'n str, &'n str)>) {
    row.decorations.push(Decoration::Label { text: format!("<{label}>"), active: true });
    if !matches!(row.widget, Widget::Number { .. }) {
        return;
    }
    let choice = |(value, name): (&str, &str)| Choice { value: value.to_owned(), label: format!("{value}: {name}") };
    row.widget = Widget::Enum { options: Options::Inline(options.map(choice).collect()) };
}
