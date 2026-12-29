//! DB and DB_NT prefab placements. An AEP has one marker in the parent map and one
//! selectable placement per member. Repeated models share the same resource handle.
use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::{Project, ProjectType, Result, TaskContext};
use sb_maps::meta::{MapData, ModelNames};
use sb_project::locators::models;
use sb_project::project_model::{containers_game, read_options};
use sb_render::collision::CollisionResource;
use sb_render::flver_model::ModelResource;
use sb_render::mesh_proxies::{MeshLook, MeshProxy, MeshSource};
use sb_render::scene_core::SelectableId;
use sb_settings::{RenderFilter, Settings};

use super::assets::{collision_type, Requests};
use super::dressing::{Layer, Layers};
use super::snapshot::Snapshot;
use super::Scene;
use crate::companion::prefab::{members, Member};
use crate::havok_banks::Layer as CollisionLayer;

#[derive(PartialEq)]
struct Requested {
    objects: bool,
    textures: bool,
    collision: Option<CollisionLayer>,
}

#[derive(Default)]
pub(super) struct Cache {
    trees: Option<ModelNames>,
    requested: Option<Requested>,
    files: HashMap<String, Vec<Member>>,
    placed: HashMap<u32, (String, Arc<Layer>)>,
}

impl Cache {
    pub fn snapshot(&mut self, project: &Project, snapshot: &Snapshot) {
        if self.trees.is_none() && snapshot.maps.iter().any(|map| !map.prefabs.is_empty()) {
            self.trees = project.parts.get::<MapData>().ok().map(|data| data.speed_trees.clone());
        }
    }

    pub fn prepare(
        &mut self,
        cx: &TaskContext,
        scene: &Scene,
        snapshot: &Snapshot,
        settings: &Settings,
        reload: bool,
    ) -> Result<Layers> {
        let mut placements = Layers::new();
        let game = scene.stage.options.game;
        if !matches!(game, ProjectType::DB | ProjectType::DB_NT) {
            return Ok(placements);
        }
        if reload {
            self.placed.clear();
            self.files.clear();
        }
        let mut requests = Requests::default();
        let pool = scene.assets.resources.default_pool();
        let project = pool.project();
        let options = read_options(containers_game(game)?, settings);
        let layer = snapshot.layers.first().copied().unwrap_or(CollisionLayer::Low);
        let load = &settings.map_editor;
        let requested = Requested {
            objects: load.MapEditor_ModelLoad_Objects,
            textures: settings.viewport.Viewport_Enable_Texturing && load.MapEditor_TextureLoad_Objects,
            collision: (load.MapEditor_ModelLoad_Collisions && load.MapEditor_BasicFilter_ObjectCollision)
                .then_some(layer),
        };
        if self.requested.as_ref() != Some(&requested) {
            self.placed.clear();
        }
        self.requested = Some(requested);
        let layer = collision_type(layer);
        let mut pending = Vec::new();
        for (&id, name) in snapshot.maps.iter().flat_map(|m| &m.prefabs) {
            cx.check()?;
            if let Some((previous, meshes)) = self.placed.get(&id) {
                if previous == name {
                    placements.insert(id, meshes.clone());
                    continue;
                }
            }
            let file = self.files.entry(name.to_ascii_lowercase()).or_insert_with(|| {
                members(project, name, &options).unwrap_or_else(|e| {
                    tracing::warn!("Couldn't read prefab {name}: {e}");
                    vec![]
                })
            });
            let mut meshes = Layer::default();
            for member in file {
                let model = &member.model;
                let mut add = |source, filter| {
                    let look = MeshLook {
                        visible: false,
                        selects: Some(SelectableId(id.into())),
                        filter,
                        ..Default::default()
                    };
                    meshes.proxies.push((member.world, MeshProxy::new(&scene.stage.scene, [source], look)));
                };
                if load.MapEditor_ModelLoad_Objects && !self.trees.as_ref().is_some_and(|trees| trees.contains(model)) {
                    let asset = models::object(project, model);
                    let handle = pool.find::<ModelResource>(&asset.name());
                    add(MeshSource::resource(&handle), RenderFilter::Object);
                    requests.dressing(asset, model, settings);
                }
                if load.MapEditor_ModelLoad_Collisions && load.MapEditor_BasicFilter_ObjectCollision {
                    let Some(asset) = models::placed_object_collision(project, model, layer)
                        .filter(|a| a.container(project).is_some())
                    else {
                        continue;
                    };
                    let handle = pool.find::<CollisionResource>(&asset.name());
                    add(MeshSource::resource(&handle), RenderFilter::ObjectCollision);
                    requests.collision(asset);
                }
            }
            let meshes = Arc::new(meshes);
            pending.push((id, (name.clone(), meshes.clone())));
            placements.insert(id, meshes);
        }
        if !pending.is_empty() {
            requests.load(cx, scene, settings, reload)?;
        }
        cx.check()?;
        self.placed.extend(pending);
        self.placed.retain(|id, _| placements.contains_key(id));
        if placements.is_empty() {
            self.files.clear();
        }
        Ok(placements)
    }
}
