//! C# MapResourceHandler and MsbEntity. Resolve file names by game and group loads by archive. Keep
//! edited HKX documents separate from the on-disk cache, so editing one project never changes another.
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use sb_contract::{DocId, Result, TaskContext};
use sb_havok::HavokDocument;
use sb_project::locators::{models, textures, ResourceDescriptor};
use sb_project::project_model::ProjectModel;
use sb_render::collision::{collision_color, transparent, CollisionResource, HavokNavmeshResource, NavmeshResource};
use sb_render::flver_model::ModelResource;
use sb_render::mesh_proxies::{MeshPart, MeshSource};
use sb_render::resources::{AccessLevel, Kind, Kinds, LoadOptions};
use sb_settings::settings::HavokCollisionType;
use sb_settings::{RenderFilter, Settings, ViewportSettings};

use super::snapshot::{Fog, MapObjects, Object, Snapshot};
use super::{failed, Scene};
use crate::havok_banks::Layer;

#[derive(Clone)]
pub(super) struct Asset {
    kind: Kind,
    descriptor: ResourceDescriptor,
    connect: bool,
    doc: Option<Arc<HavokDocument>>,
}

impl PartialEq for Asset {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.connect == other.connect
            && self.descriptor == other.descriptor
            && match (&self.doc, &other.doc) {
                (None, None) => true,
                (Some(l), Some(r)) => Arc::ptr_eq(l, r),
                _ => false,
            }
    }
}

impl Asset {
    pub fn is_model(&self) -> bool {
        self.kind == Kind::Model
    }

    pub fn collision_color(&self, config: &ViewportSettings) -> Option<[u8; 4]> {
        if self.kind != Kind::Collision {
            return None;
        }
        let path = self.descriptor.virtual_path.as_deref().unwrap_or_default();
        let file = path.rsplit('/').next().unwrap_or_default();
        Some(collision_color(config, file, path, self.connect))
    }

    fn new(kind: Kind, descriptor: ResourceDescriptor) -> Self {
        Self { kind, descriptor, connect: false, doc: None }
    }

    fn from_map(
        snapshot: &Snapshot,
        map: DocId,
        kind: Kind,
        descriptor: ResourceDescriptor,
        connect: bool,
    ) -> Option<Self> {
        let file = descriptor.virtual_path.as_deref().unwrap_or_default().rsplit('/').next().unwrap_or_default();
        let name = if kind == Kind::HavokNavmesh { file.trim_end_matches(".hkx") } else { file };
        let key = (map, name.to_ascii_lowercase());
        if snapshot.removed.contains(&key) {
            return None;
        }
        let doc = snapshot.edits.get(&key).cloned();
        Some(Self { kind, descriptor, connect, doc })
    }

    pub fn loaded_model(&self, scene: &Scene) -> Option<(Arc<sb_render::resources::Source>, Arc<ModelResource>)> {
        if !self.is_model() {
            return None;
        }
        scene.assets.resources.default_pool().find::<ModelResource>(&self.descriptor.name()).with_source()
    }

    pub fn source(&self, scene: &Scene, parts: &Parts) -> MeshSource {
        if let Some(doc) = &self.doc {
            let key = (Arc::as_ptr(doc) as usize, self.connect);
            return MeshSource::parts(parts.get(&key).into_iter().flatten().cloned());
        }
        let pool = if self.connect {
            scene.assets.resources.connect_collision_pool()
        } else {
            scene.assets.resources.default_pool()
        };
        let name = self.descriptor.name();
        match self.kind {
            Kind::Model => MeshSource::resource(&pool.find::<ModelResource>(&name)),
            Kind::Collision => MeshSource::resource(&pool.find::<CollisionResource>(&name)),
            Kind::Navmesh => MeshSource::resource(&pool.find::<NavmeshResource>(&name)),
            Kind::HavokNavmesh => MeshSource::resource(&pool.find::<HavokNavmeshResource>(&name)),
            Kind::Texture => unreachable!("a texture isn't a mesh"),
        }
    }
}

pub(super) type Parts = HashMap<(usize, bool), Vec<Arc<MeshPart>>>;

#[derive(Default, PartialEq)]
pub(super) struct Sources {
    pub assets: Vec<Asset>,
    /// A map collision mesh has one source per resolved collision file.
    pub collision_layers: Vec<Layer>,
    pub object_collision: Option<Asset>,
}

#[derive(Default)]
pub(super) struct Requests {
    textures: HashSet<ResourceDescriptor>,
    wanted: HashSet<ResourceDescriptor>,
    connects: HashSet<ResourceDescriptor>,
    edited: HashMap<(usize, bool), Asset>,
}

pub(super) fn collision_type(layer: Layer) -> HavokCollisionType {
    match layer {
        Layer::High => HavokCollisionType::High,
        Layer::Low => HavokCollisionType::Low,
        Layer::FallProtection => HavokCollisionType::FallProtection,
    }
}

impl Requests {
    pub fn resolve(
        &mut self,
        project: &ProjectModel,
        settings: &Settings,
        snapshot: &Snapshot,
        map: &MapObjects,
        item: &Object,
    ) -> Arc<Sources> {
        let mut result = Sources::default();
        let Some(name) = item.model.as_deref() else { return Arc::new(result) };
        let folder = &map.assets;
        let map_name = || models::map_asset_name(project, folder, name);
        let load = &settings.map_editor;
        let texture = settings.viewport.Viewport_Enable_Texturing;
        let push = |object: &mut Sources, descriptor| object.assets.push(Asset::new(Kind::Model, descriptor));
        let filter = item.filter;
        if filter == RenderFilter::MapPiece && load.MapEditor_ModelLoad_MapPieces {
            if let Some(asset) = map_name() {
                push(&mut result, models::map_piece(project, folder, &asset));
            }
        } else if (filter == RenderFilter::Character || filter == RenderFilter::DummyEnemy)
            && load.MapEditor_ModelLoad_Characters
        {
            push(&mut result, models::character(project, name));
            if texture && load.MapEditor_TextureLoad_Characters {
                self.textures.insert(textures::character_textures(project, name));
            }
        } else if filter == RenderFilter::Object
            || filter == RenderFilter::DummyAsset
            || filter == RenderFilter::SpeedTree
        {
            if map.prefabs.contains_key(&item.id)
                || (item.icon.marker == sb_render::debug_primitives::Marker::SpeedTree
                    && !matches!(
                        project.descriptor.project_type,
                        sb_contract::ProjectType::ER | sb_contract::ProjectType::NR
                    ))
            {
                return Arc::new(result);
            }
            if load.MapEditor_ModelLoad_Objects {
                push(&mut result, models::object(project, name));
                if texture && load.MapEditor_TextureLoad_Objects {
                    if name.get(..3).is_some_and(|p| p.eq_ignore_ascii_case("aeg")) {
                        self.textures.insert(textures::asset_textures(name));
                    } else {
                        self.textures.insert(textures::object_textures(name));
                    }
                }
            }
            if load.MapEditor_ModelLoad_Collisions && load.MapEditor_BasicFilter_ObjectCollision {
                let layer = collision_type(snapshot.layers.first().copied().unwrap_or(Layer::Low));
                result.object_collision =
                    models::placed_object_collision(project, name, layer).map(|d| Asset::new(Kind::Collision, d));
            }
        } else if filter == RenderFilter::Collision && load.MapEditor_ModelLoad_Collisions {
            if let Some(asset) = map_name() {
                for &layer in &snapshot.layers {
                    if let Some(asset) = models::map_collision(project, folder, &asset, collision_type(layer))
                        .and_then(|file| Asset::from_map(snapshot, map.id, Kind::Collision, file, false))
                    {
                        result.collision_layers.push(layer);
                        result.assets.push(asset);
                    }
                }
            }
        } else if filter == RenderFilter::ConnectCollision && load.MapEditor_ModelLoad_Collisions {
            if let Some(file) = map_name().and_then(|asset| models::connect_collision(project, folder, &asset)) {
                result.assets.extend(Asset::from_map(snapshot, map.id, Kind::Collision, file, true));
            }
        } else if filter == RenderFilter::NavVolume && load.MapEditor_ModelLoad_Navmeshes {
            if let Some(file) = models::nav_volume(name) {
                result.assets.push(Asset::new(Kind::HavokNavmesh, file));
            }
        } else if filter == RenderFilter::Navmesh && load.MapEditor_ModelLoad_Navmeshes {
            if let Some(file) = map_name().and_then(|asset| models::nvm(project, folder, &asset)) {
                result.assets.push(Asset::new(Kind::Navmesh, file));
            } else {
                let file = models::navmesh(folder, name);
                result.assets.extend(Asset::from_map(snapshot, map.id, Kind::HavokNavmesh, file, false));
            }
        }
        Arc::new(result)
    }

    pub fn add(&mut self, sources: &Sources) {
        for asset in sources.assets.iter().chain(&sources.object_collision) {
            if let Some(doc) = &asset.doc {
                self.edited.insert((Arc::as_ptr(doc) as usize, asset.connect), asset.clone());
            } else if asset.connect {
                self.connects.insert(asset.descriptor.clone());
            } else {
                self.wanted.insert(asset.descriptor.clone());
            }
        }
    }

    pub fn map_textures(&mut self, project: &ProjectModel, map: &MapObjects, settings: &Settings) {
        if !settings.viewport.Viewport_Enable_Texturing {
            return;
        }
        if settings.map_editor.MapEditor_TextureLoad_MapPieces {
            self.textures.extend(textures::map_textures(project, &map.assets));
        }
        if settings.map_editor.MapEditor_TextureLoad_Misc {
            self.textures.insert(textures::system_textures());
        }
    }

    pub fn collision(&mut self, descriptor: ResourceDescriptor) {
        self.wanted.insert(descriptor);
    }

    pub fn dressing(&mut self, descriptor: ResourceDescriptor, name: &str, settings: &Settings) {
        self.wanted.insert(descriptor);
        if settings.viewport.Viewport_Enable_Texturing && settings.map_editor.MapEditor_TextureLoad_Objects {
            if name.get(..3).is_some_and(|p| p.eq_ignore_ascii_case("aeg")) {
                self.textures.insert(textures::asset_textures(name));
            } else {
                self.textures.insert(textures::object_textures(name));
            }
        }
    }

    pub fn fog_textures(&mut self, fog: &Fog) {
        for name in [&fog.height, &fog.color].into_iter().flatten() {
            if let Some(asset) = name.get(..10).filter(|s| s.get(..3).is_some_and(|v| v.eq_ignore_ascii_case("aet"))) {
                self.textures.insert(textures::asset_textures(&asset.to_ascii_lowercase()));
            }
        }
    }

    pub fn load(self, cx: &TaskContext, scene: &Scene, settings: &Settings, reload: bool) -> Result<Parts> {
        let resources = &scene.assets.resources;
        let pool = resources.default_pool();
        let options = LoadOptions { reload, ..Default::default() };
        let textures = LoadOptions { kinds: Kinds::of(Kind::Texture), ..options.clone() };
        pool.load_assets(&self.textures, &textures, false);
        let connect = LoadOptions { connect_collision: true, kinds: Kinds::of(Kind::Collision), ..options.clone() };
        let loads = [
            pool.load_assets(&self.wanted, &options, true),
            resources.connect_collision_pool().load_assets(&self.connects, &connect, true),
        ];
        let mut parts = HashMap::new();
        let game = scene.stage.options.game;
        let card = &scene.stage.card.resources;
        let config = &settings.viewport;
        for (key, asset) in self.edited {
            cx.check()?;
            let color = asset.collision_color(config);
            let Some(doc) = asset.doc else { continue };
            let loaded = if let Some(color) = color {
                CollisionResource::from_document(card, doc, AccessLevel::Drawing, color, transparent(config, game))
                    .map_err(failed)?
                    .parts
            } else {
                HavokNavmeshResource::from_document(card, doc, AccessLevel::Drawing, game, config)
                    .map_err(failed)?
                    .parts
            };
            parts.insert(key, loaded);
        }
        for load in loads {
            while !load.wait(Duration::from_millis(100)) {
                cx.check()?;
                if !scene.stage.viewport.is_open() {
                    return Err(sb_contract::AppError::not_found("The map viewport is closed"));
                }
            }
        }
        Ok(parts)
    }
}

#[test]
fn fog_textures_share_their_asset_binder_and_ignore_short_names() {
    let mut requests = Requests::default();
    requests.fog_textures(&Fog { id: 0, height: Some("AET822_009_1m".into()), color: Some("AET822".into()) });
    requests.fog_textures(&Fog { id: 1, height: None, color: Some("aet822_009_1c".into()) });
    assert_eq!(requests.textures, HashSet::from([textures::asset_textures("aet822_009")]));
}
