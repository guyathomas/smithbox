//! The buttons under the fields of a row that go to a map or a model.

use ed_param::bank::ParamBanks;
use ed_param::ui_fields::ID;
use sb_contract::{Decoration, Decorator, Project, ProjectType, PropertyRow, Result, Target};
use sb_maps::read::map_names;
use sb_params::{Param, Value};
use sb_project::project_model::{AliasType, FileKind, ProjectModel};
use sb_settings::{Localization, Settings};
use serde_json::json;

use super::places::{asset_name, bullet_model, item_lot, object_of};

/// For the rows of params.
pub struct MapButtons;

/// One with the text of a key. `command` goes there; without one the treasure of `row` is searched first.
fn button(label: String, tip: String, command: Option<String>, row: Option<u32>) -> Decoration {
    let data = json!({ "label": label, "tip": tip, "command": command, "row": row });
    Decoration::Custom { name: "param/map-link".to_owned(), data }
}

/// A row with what is known of its project.
struct Row<'a> {
    model: &'a ProjectModel,
    words: &'a Localization,
    game: ProjectType,
    param: &'a Param,
    name: &'a str,
    index: usize,
    uid: u32,
}

impl Row<'_> {
    fn value(&self, field: &str) -> Option<Value> {
        self.param.value(self.index, self.param.column(field)?).ok()
    }

    fn has_map(&self, map: &str) -> bool {
        map_names(self.model).contains(&map)
    }

    fn id(&self) -> i32 {
        self.param.rows()[self.index].id
    }

    /// Under the ID: the object that the row is for, or the treasure that gives it.
    fn map_buttons(&self) -> Vec<Decoration> {
        let label = || self.words.get("PARAM_MapRef_Action_View_In_Map").to_owned();
        let number = |field: &str| self.value(field)?.to_f64().ok().map(|value| value as i64);
        let object = object_of(self.game, self.name, self.id(), number).filter(|object| self.has_map(&object.map));
        let object = object.map(|object| {
            let command = match object.entity_id {
                0 => format!("map/load/{}", object.map),
                id => format!("map/idselect/enemy/{}/{id}", object.map),
            };
            button(label(), self.words.get(object.tip).to_owned(), Some(command), None)
        });
        let lot = item_lot(self.game, self.name, self.id()).filter(|lot| self.has_map(&lot.map));
        let lot = lot.map(|_| {
            let tip = self.words.get("PARAM_MapRef_Action_View_In_Map_treasure_TT").to_owned();
            button(label(), tip, None, Some(self.uid))
        });
        object.into_iter().chain(lot).collect()
    }

    /// Under the ID: the asset that the row is for, if the project has it.
    fn asset(&self) -> Option<Decoration> {
        if self.name != "AssetEnvironmentGeometryParam" || !matches!(self.game, ProjectType::ER | ProjectType::AC6) {
            return None;
        }
        let asset = asset_name(self.id())?;
        let assets = self.model.locator.list(FileKind::Assets);
        assets.iter().find(|file| file.name.eq_ignore_ascii_case(&asset))?;
        let alias = self.model.aliases.name(AliasType::Assets, &asset.to_lowercase()).unwrap_or_default();
        let label = self.words.format("PARAM_MapRef_Action_View_Model_ID", &[&asset]);
        Some(button(label, format!("{asset}: {alias}"), Some(format!("model/load/{asset}/Asset")), None))
    }

    /// Under a field that names a model.
    fn model_at(&self, field: &str) -> Option<Decoration> {
        let model = match (self.game, field) {
            (ProjectType::ER, "model0Name" | "model1Name") | (ProjectType::AC6, "modelName" | "simpleModelName")
                if self.name.contains("GrassTypeParam") =>
            {
                self.value(field)?.to_string()
            }
            (ProjectType::ER | ProjectType::DS3, "assetNo_Hit") | (ProjectType::AC6, "assetCreationAssetId")
                if self.name.contains("Bullet") =>
            {
                bullet_model(self.game, self.value(field)?.to_i32().ok()?)?
            }
            _ => return None,
        };
        let text = |key| self.words.get(key).to_owned();
        (!model.is_empty()).then(|| {
            let (label, tip) = (text("PARAM_MapRef_Action_View_Model"), text("PARAM_MapRef_Action_View_Model_TT"));
            button(label, tip, Some(format!("model/load/{model}/Asset")), None)
        })
    }
}

impl Decorator for MapButtons {
    /// Of the first object, whose values the grid shows.
    fn decorate(&self, project: &Project, target: &Target, lines: &mut [PropertyRow]) -> Result<()> {
        let banks = project.parts.get::<ParamBanks>()?;
        let settings = project.shared.get::<Settings>();
        let settings = &settings.param_editor;
        let words = project.shared.get::<Localization>();
        let model = project.parts.get::<ProjectModel>()?;
        let descriptor = &model.descriptor;
        let has_maps = settings.ParamEditor_Field_List_Display_Map_Link && descriptor.enable_map_editor;
        let has_models = settings.ParamEditor_Field_List_Display_Model_Link && descriptor.enable_model_editor;
        let Some(&uid) = target.objects.first().filter(|_| has_maps || has_models) else { return Ok(()) };
        let Some((doc, index)) = banks.find(uid) else { return Ok(()) };
        let game = descriptor.project_type;
        let row = Row { model, words: &words, game, param: doc.param(), name: &doc.name, index, uid };
        for line in lines {
            match line.path.as_str() {
                ID => {
                    if has_maps {
                        line.decorations.extend(row.map_buttons());
                    }
                    if has_models {
                        line.decorations.extend(row.asset());
                    }
                }
                _ if has_models => line.decorations.extend(row.model_at(&line.name)),
                _ => {}
            }
        }
        Ok(())
    }
}
