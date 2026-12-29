//! A map's player-like characters wear their CharaInitParam equipment. Queue all of the parts
//! before waiting so a crowded map can share both the resource workers and loaded models.
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use ed_preview::animation::{Source, Target};
use ed_preview::composition::{Characters, COMPOSITE_MODEL};
use ed_preview::wardrobe::Clothes;
use sb_contract::{AppError, Result, TaskContext};
use sb_project::locators::models;
use sb_render::mesh_proxies::{MeshLook, MeshProxy};
use sb_render::resources::Load;
use sb_render::scene_core::SelectableId;
use sb_resources::animation_data::ModelKind;
use sb_settings::Settings;

use super::assets::Sources;
use super::snapshot::Object;
use super::Scene;

pub(super) struct Character {
    pub mesh: Arc<MeshProxy>,
    outfit: Arc<Clothes>,
}

impl Character {
    pub fn load(
        cx: &TaskContext,
        scene: &Scene,
        wanted: &BTreeMap<u32, (Arc<Object>, Arc<Sources>)>,
        settings: &Settings,
    ) -> Result<HashMap<u32, Self>> {
        let options = &settings.map_editor;
        let mut characters = HashMap::new();
        if !options.MapEditor_ModelLoad_Characters || !options.MapEditor_Enable_Character_Composition {
            return Ok(characters);
        }
        let mut costumes = HashMap::<i32, Arc<Clothes>>::new();
        let mut loads = Vec::new();
        for (&id, (item, _)) in wanted {
            let Some(row) = item.character else { continue };
            cx.check()?;
            let outfit = match costumes.get(&row) {
                Some(existing) => existing.clone(),
                None => {
                    let appearance = cx.read(|project| Ok(Characters::of(project)?.of_row(row, None)))?;
                    let clothes = Arc::new(Clothes::prepare(cx, &appearance)?);
                    costumes.insert(row, clothes.clone());
                    clothes
                }
            };
            let look = MeshLook {
                world: item.world,
                filter: item.filter,
                selects: Some(SelectableId(id.into())),
                ..Default::default()
            };
            let texture = settings.viewport.Viewport_Enable_Texturing && options.MapEditor_TextureLoad_Characters;
            if let Some(mesh) = outfit.draw(&scene.assets.resources, &scene.stage.scene, look, &item.name, texture) {
                loads.push(mesh.load);
                characters.insert(id, Self { mesh: Arc::new(mesh.proxy), outfit });
            }
        }
        let all = Load::all(loads);
        while !all.wait(Duration::from_millis(100)) {
            cx.check()?;
            if !scene.stage.viewport.is_open() {
                return Err(AppError::not_found("The map viewport is closed"));
            }
        }
        characters.retain(|_, character| character.mesh.has_triangles());
        Ok(characters)
    }

    pub fn target(&self, scene: &Scene) -> Option<Arc<Target>> {
        let project = scene.assets.resources.default_pool().project();
        let file = models::character(project, COMPOSITE_MODEL).container(project)?;
        let source = Source::new(COMPOSITE_MODEL, ModelKind::Character, file);
        Some(Arc::new(Target::new(source, vec![]).with_parts(&self.mesh, self.outfit.animated.clone())))
    }
}
