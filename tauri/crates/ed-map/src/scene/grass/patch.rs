//! Only the MSB slots, model file names and relevant param fields cross the project lock.
use std::collections::HashMap;
use std::sync::Arc;

use ed_param::bank::ParamBanks;
use ed_preview::composition::FieldRow;
use sb_contract::{DocId, Project, ProjectType};
use sb_fields::{Object, Value};
use sb_project::locators::models::map_asset_name;
use sb_project::project_model::ProjectModel;
use sb_viewport::ObjectKind;

use super::scatter::{seed, GrassType};
use crate::scene::groups::field;
use crate::scene::snapshot;
use crate::session::OpenMap;

#[derive(Clone, Debug, PartialEq)]
pub(in crate::scene) struct Patch {
    pub file: String,
    pub types: [i32; 6],
    pub seed: i32,
}

fn slots(game: ProjectType, fields: &dyn Object) -> Option<[i32; 6]> {
    use ProjectType::*;
    let entry = |v: &Value| if let Value::I32(i) = v { *i } else { -1 };
    let ids = match game {
        SDT | ER => {
            let prefix = if game == SDT { "GrassTypeParamID" } else { "GrassParamId" };
            let first = field(fields, &format!("{prefix}0"))?;
            std::array::from_fn(|i| {
                if i == 0 {
                    entry(&first)
                } else {
                    field(fields, &format!("{prefix}{i}")).as_ref().map_or(-1, entry)
                }
            })
        }
        AC6 | NR | DB_NT => {
            let name = if game == AC6 { "GrassTypeParamIds" } else { "GrassParamIds" };
            let Value::Array(ids) = field(fields, name)? else { return None };
            std::array::from_fn(|i| ids.get(i).map_or(-1, entry))
        }
        _ => return None,
    };
    ids.iter().any(|id| *id > 0).then_some(ids)
}

impl Patch {
    pub fn of(project: &ProjectModel, map: &OpenMap, assets: &str, item: &snapshot::Object) -> Option<Self> {
        let model = item.model.as_ref()?;
        if !matches!(item.kind, ObjectKind::MapPiece | ObjectKind::Asset) {
            return None;
        }
        let types = slots(project.descriptor.project_type, map.fields(item.id)?)?;
        let file =
            if item.kind == ObjectKind::MapPiece { map_asset_name(project, assets, model)? } else { model.clone() };
        Some(Self { file: file.to_ascii_lowercase(), types, seed: seed(&map.name_of(item.id)) })
    }
}

#[derive(Default)]
pub(super) struct Types {
    pub version: Option<(DocId, u64)>,
    pub rows: HashMap<i32, Arc<GrassType>>,
}
impl Types {
    pub fn refresh(&mut self, project: &Project, docs: &mut Vec<DocId>) {
        let Some(doc) = project.parts.get::<ParamBanks>().ok().and_then(|banks| banks.primary.get("GrassTypeParam"))
        else {
            *self = Self::default();
            return;
        };
        docs.push(doc.id);
        let version = Some((doc.id, doc.changes()));
        if self.version == version {
            return;
        }
        self.version = version;
        self.rows.clear();
        for row in FieldRow::all(doc.param()) {
            if row.id() > 0 {
                if let Some(kind) = kind(row) {
                    self.rows.entry(row.id()).or_insert_with(|| Arc::new(kind));
                }
            }
        }
    }
}

fn kind(row: FieldRow<'_>) -> Option<GrassType> {
    let model_name =
        ["model0Name", "modelName", "simpleModelName"].into_iter().find_map(|field| match row.value(field) {
            Some(sb_params::Value::Text(text)) if !text.is_empty() => Some(text),
            _ => None,
        })?;
    let number =
        |name, fallback| row.value(name).and_then(|v| v.to_f32().ok()).filter(|v| v.is_finite()).unwrap_or(fallback);
    Some(GrassType {
        model_name,
        base_density: number("baseDensity", 1.0),
        normal_influence: number("normalInfluence", 0.0),
        inclination_max: number("inclinationMax", 90.0),
        inclination_jitter: number("inclinationJitter", 0.0),
        scale_base_min: number("scaleBaseMin", 100.0),
        scale_base_max: number("scaleBaseMax", 100.0),
        scale_height_min: number("scaleHeightMin", 100.0),
        scale_height_max: number("scaleHeightMax", 100.0),
        orientation_angle: number("orientationAngle", -1.0),
        orientation_range: number("orientationRange", -1.0),
        spacing: number("spacing", 0.0),
    })
}
