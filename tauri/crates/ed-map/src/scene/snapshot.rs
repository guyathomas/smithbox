//! Resolve object roles and placement under the project lock. Geometry and disk reads happen afterwards.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use ed_preview::wardrobe::Dependencies;
use parking_lot::Mutex;

use super::lights::Lamp;
use sb_assets::Light;
use sb_contract::{DocId, Project, ProjectType, Result};
use sb_fields::Value;
use sb_havok::HavokDocument;
use sb_io::Matrix4x4;
use sb_msb::Shape;
use sb_project::{locators::asset_map_id, project_model::ProjectModel};
use sb_render::debug_primitives::{light_shape, Marker};

use sb_settings::{MapEditorSettings, RenderFilter};
use sb_viewport::{DrawGroups, ObjectKind, Transform};

use super::groups::{draw_groups, field};
use crate::entities::{Places, Role};
use crate::generators;
use crate::havok_banks::{self, HavokFiles, Layer};
use crate::page::is_hidden;
use crate::session::{Entity, EntityData, EntityKind, FileKind, MapSession, MapViews, OpenMap};

pub(super) struct Snapshot {
    pub maps: Vec<Arc<MapObjects>>,
    pub docs: Vec<DocId>,
    pub active: Option<DocId>,
    pub alias: Option<String>,
    pub selected: Vec<u32>,
    pub hidden: HashSet<u32>,
    pub mask: crate::visibility::Mask,
    pub layers: Vec<Layer>,
    pub grass: super::dressing::Layers,
    pub prefabs: super::dressing::Layers,
    pub sekiro: super::sekiro::Visuals,
    pub removed: HashSet<(DocId, String)>,
    pub edits: HashMap<(DocId, String), Arc<HavokDocument>>,
}

pub(super) struct MapObjects {
    pub id: DocId,
    pub name: String,
    pub assets: String,
    pub items: BTreeMap<u32, Arc<Object>>,
    pub params: Dependencies,
    generator_params: Vec<(DocId, u64)>,
    pub fog_ids: BTreeSet<i32>,
    pub draw: Option<Arc<super::draw_param::Parts>>,
    pub irradiance: Option<Arc<super::irradiance::Sources>>,
    pub lightmaps: Option<Arc<super::lightmaps::Map>>,
    pub patches: BTreeMap<u32, super::grass::Patch>,
    pub prefabs: BTreeMap<u32, String>,
}

#[derive(Clone, PartialEq)]
pub(super) struct Fog {
    pub id: i32,
    pub height: Option<String>,
    pub color: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Icon {
    pub marker: Marker,
    pub fill: Option<Marker>,
    pub shape: Matrix4x4,
}

impl Icon {
    fn pair(marker: Marker, fill: Marker) -> Self {
        Self { marker, fill: Some(fill), shape: Matrix4x4::IDENTITY }
    }
    fn only(marker: Marker) -> Self {
        Self { marker, fill: None, shape: Matrix4x4::IDENTITY }
    }
}

pub(super) struct Object {
    pub map: DocId,
    pub id: u32,
    pub name: String,
    pub kind: ObjectKind,
    pub filter: RenderFilter,
    pub model: Option<String>,
    /// CharaInitParam row, or -1 for the bare composite body.
    pub character: Option<i32>,
    pub pose: Option<i32>,
    pub masks: Option<Vec<bool>>,
    pub region: Option<String>,
    pub icon: Icon,
    pub world: Matrix4x4,
    pub place: Transform,
    pub groups: Arc<DrawGroups>,
    /// Cached independently of the viewport setting so a toggle needs no new snapshot.
    pub shadows: (bool, bool),
    pub hit_filter: Option<i32>,
    pub scene_sub: Option<i32>,
    pub light: Option<Lamp>,
    pub fog: Option<Fog>,
}

impl Snapshot {
    pub fn of(project: &Project, view: u32) -> Result<Self> {
        let session = project.parts.get::<MapSession>()?;
        let model = project.parts.get::<ProjectModel>()?;
        let current = project.parts.get::<MapViews>()?.get(view)?;
        let mut result = Self {
            maps: vec![],
            docs: vec![],
            active: None,
            alias: None,
            selected: current.objects().to_vec(),
            hidden: HashSet::new(),
            mask: crate::visibility::mask(project, view)?,
            layers: havok_banks::visible_layers(project)?,
            grass: BTreeMap::new(),
            prefabs: BTreeMap::new(),
            sekiro: Default::default(),
            edits: HashMap::new(),
            removed: HashSet::new(),
        };
        let params = Dependencies::of(project, true, true);
        result.docs.extend(params.docs());
        for map in session.maps().iter().filter(|map| map.view() == view) {
            // OpenMap invalidates this cache when the map changes. A parameter edit can also
            // affect masks, equipment or DS2 generator rows without touching the MSB.
            let generator_params = generators::scene_versions(project, map);
            result.docs.extend(generator_params.iter().map(|(doc, _)| *doc));
            let cache = map.derived(|_| Mutex::<Option<Arc<MapObjects>>>::default());
            let objects = {
                let mut state = cache.lock();
                if state.as_ref().is_some_and(|held| held.params != params || held.generator_params != generator_params)
                {
                    *state = None;
                }
                state
                    .get_or_insert_with(|| {
                        Arc::new(MapObjects::of(project, model, map, params.clone(), generator_params))
                    })
                    .clone()
            };
            if current.map() == Some(map.name()) {
                result.active = Some(map.id());
                let alias = sb_maps::read::map_alias(model, map.name());
                result.alias = (!alias.is_empty()).then(|| alias.to_owned());
            }
            result.docs.extend(map.docs());
            result.hidden.extend(objects.items.keys().copied().filter(|id| is_hidden(project, *id)));
            result.maps.push(objects);
            // A loaded HKX is the authority even when it was just undone to the original bytes. The bank's
            // arcs are shared with the history. On a subsequent edit only proxies using the replaced arc change.
            if let Ok(bank) = project.parts.get::<HavokFiles>() {
                for kind in [FileKind::Collision, FileKind::Navmesh] {
                    result
                        .removed
                        .extend(bank.removed_names(map.id(), kind).map(|name| (map.id(), name.to_ascii_lowercase())));
                    for file in bank.of(map.id(), kind) {
                        if let Some(held) = file.document() {
                            result.edits.insert((map.id(), file.name().to_ascii_lowercase()), held.clone());
                        }
                    }
                }
            }
        }
        Ok(result)
    }
}

impl MapObjects {
    fn of(
        project: &Project,
        model: &ProjectModel,
        map: &OpenMap,
        params: Dependencies,
        generator_params: Vec<(DocId, u64)>,
    ) -> Self {
        let places = Places::of(project, map);
        let names: HashMap<_, _> =
            havok_banks::nav_mesh_files(project, map.id()).unwrap_or_default().into_iter().collect();
        let primary = super::lights::primary(map);
        let mut prefabs = BTreeMap::new();
        let game = model.descriptor.project_type;
        let items: BTreeMap<_, _> = map
            .objects()
            .iter()
            .copied()
            .filter_map(|id| {
                let entity = map.entity(id).ok()?;
                let mut item = Object::of(map, entity, id, &places, names.get(&id), game, primary)?;
                item.name = places.shown_name(id);
                if game == ProjectType::BB && item.kind == ObjectKind::Asset && item.model.as_deref() == Some("o000613")
                {
                    item.light = Some(Lamp::lantern(&item.world));
                }
                if item.kind == ObjectKind::Asset {
                    if let (Some(name), Some(fields)) = (item.model.as_deref(), map.fields(id)) {
                        let data = project.parts.get::<sb_maps::meta::MapData>().ok();
                        if entity.role() == Some(Role::PrefabAsset) && crate::companion::prefab::is_prefab(name) {
                            prefabs.insert(id, name.to_owned());
                        } else if data.is_some_and(|d| d.speed_trees.contains(name)) {
                            item.icon = Icon::only(Marker::SpeedTree);
                            if item.filter != RenderFilter::DummyAsset {
                                item.filter = RenderFilter::SpeedTree;
                            }
                        } else {
                            item.pose = super::animation::pose(game, name, fields, data);
                        }
                    }
                } else if item.kind == ObjectKind::Enemy {
                    if entity.kind() == EntityKind::DS2Generator {
                        item.model = generators::generator_model(project, id);
                    }
                    item.masks = places.model_masks(game, id);
                }
                if item.model.as_deref().is_some_and(ed_preview::composition::is_composite) {
                    let row = map.fields(id).and_then(|fields| {
                        let value = field(fields, "CharaInitID").or_else(|| field(fields, "CharaInitParamId"))?;
                        i32::try_from(value.as_integer()?).ok()
                    });
                    item.character = Some(row.unwrap_or(-1));
                }
                Some((id, Arc::new(item)))
            })
            .collect();
        let assets = asset_map_id(model, map.name()).unwrap_or_else(|| map.name().to_owned());
        let fog_ids = items.values().filter_map(|item| item.fog.as_ref().map(|f| f.id)).collect();
        let draw = (game == ProjectType::DES).then(|| Arc::new(super::draw_param::Parts::of(map)));
        let irradiance = super::irradiance::Sources::of(game, map, &items);
        let lightmaps = super::lightmaps::Map::of(game, map, &items);
        let patches = items
            .iter()
            .filter_map(|(&id, item)| Some((id, super::grass::Patch::of(model, map, &assets, item)?)))
            .collect();
        Self {
            id: map.id(),
            name: map.name().to_owned(),
            assets,
            items,
            params,
            generator_params,
            fog_ids,
            draw,
            irradiance,
            lightmaps,
            patches,
            prefabs,
        }
    }
}

fn shape_of(entity: &Entity) -> Icon {
    use Marker as M;
    match entity.entry().and_then(|e| e.shape()) {
        Some(Shape::Box { .. } | Shape::Rectangle { .. }) => Icon::pair(M::BoxRegion, M::BoxRegionFill),
        Some(Shape::Cylinder { .. } | Shape::Circle { .. }) => Icon::pair(M::CylinderRegion, M::CylinderRegionFill),
        Some(Shape::Sphere { .. }) => Icon::pair(M::SphereRegion, M::SphereRegionFill),
        _ => Icon::pair(M::PointRegion, M::PointRegionFill),
    }
}

impl Object {
    fn of(
        map: &OpenMap,
        entity: &Entity,
        id: u32,
        places: &Places,
        nav: Option<&String>,
        game: ProjectType,
        primary: Option<u32>,
    ) -> Option<Self> {
        use EntityKind as E;
        use Marker as M;
        use ObjectKind as K;
        use RenderFilter as F;
        use Role as R;
        let world = places.world_matrix(id).ok()?;
        let mut light = None;
        let mut fog = None;
        let mut model = None;
        let mut region = None;
        let mut hit_filter = None;
        let mut scene_sub = None;
        let mut shadows = (true, true);
        let (kind, filter, icon) = match entity.kind() {
            E::Part => {
                let info = map.fields(id)?;
                shadows = super::backdrop::shadows(info, true);
                if let Some(Value::String(name)) = field(info, "ModelName") {
                    if !name.is_empty() {
                        model = Some(name);
                    }
                }
                let part = Icon::pair(M::Part, M::PartFill);
                let enemy = Icon::pair(M::Enemy, M::EnemyFill);
                match entity.role() {
                    Some(R::MapPiece) => (K::MapPiece, F::MapPiece, part),
                    Some(R::DummyEnemy) => (K::Enemy, F::DummyEnemy, enemy),
                    Some(R::Enemy) => (K::Enemy, F::Character, enemy),
                    Some(R::Player) => (K::Player, F::Character, Icon::pair(M::Player, M::PlayerFill)),
                    Some(R::DummyAsset) => (K::Asset, F::DummyAsset, part),
                    Some(R::Asset | R::PrefabAsset) => (K::Asset, F::Object, part),
                    Some(R::Collision) => {
                        // Only descend into a scene lighting field. Several part fields
                        // share the generic Unk18 name on older formats.
                        scene_sub = [
                            "SceneGparamConfigStruct",
                            "SceneGparamConfig",
                            "SceneGparamData",
                            "PartStructSceneGparam",
                        ]
                        .iter()
                        .find_map(|key| {
                            let path = crate::entities::find_field(info, key)?;
                            let sb_fields::Node::Object(child) = path.node(info)? else { return None };
                            let value = field(child, "GparamSubID_Base").or_else(|| field(child, "Unk18"))?;
                            i32::try_from(value.as_integer()?).ok()
                        });
                        hit_filter = match field(info, "HitFilterID") {
                            Some(Value::U8(v)) => Some(v.into()),
                            Some(Value::I32(v)) => Some(v),
                            _ => None,
                        };
                        (K::Collision, F::Collision, part)
                    }
                    Some(R::ConnectCollision) => (K::Collision, F::ConnectCollision, part),
                    Some(R::Navmesh) => (K::Other, F::Navmesh, part),
                    _ => (K::Other, F::Object, part),
                }
            }
            E::Region | E::DS2EventLocation => {
                region = map.type_name(id).ok();
                (K::Region, F::Region, shape_of(entity))
            }
            E::Light => {
                let data = entity.data().downcast_ref::<Light>()?;
                let source = Lamp::btl(game, data, &world, primary.is_none() || entity.parent() == primary);
                let kind = source.light.light.kind;
                let icon = Icon {
                    marker: Marker::Light(kind),
                    fill: Some(Marker::LightFill),
                    shape: light_shape(kind, data.radius, data.horizontal_fov, data.vertical_fov),
                };
                light = Some(source);
                (K::Light, F::Light, icon)
            }
            E::LightProbeVolume => (K::Other, F::LightProbe, Icon::only(M::LightProbe)),
            E::AutoInvadePoint => (K::Other, F::AutoInvade, Icon::only(M::AutoInvadePoint)),
            E::MultiPlayerWall => {
                (K::Other, F::MultiPlayerWall, Icon::pair(M::MultiplayerWall, M::MultiplayerWallFill))
            }
            E::MapLimitEdge => (K::Other, F::MapLimit, Icon::pair(M::MapLimit, M::MapLimitFill)),
            E::FogVolume => {
                if let Some(volume) = entity.data().downcast_ref::<sb_mapfiles::fvb::Volume>() {
                    fog = Some(Fog {
                        id: volume.fog_id,
                        height: volume.height_map_name.clone(),
                        color: volume.color_map_name.clone(),
                    });
                }
                (K::Other, F::FogVolume, Icon::pair(M::FogVolume, M::FogVolumeFill))
            }
            E::DS2Generator => (K::Enemy, F::Character, Icon::pair(M::Enemy, M::EnemyFill)),
            E::Navmesh if game == ProjectType::AC6 && super::slicing::in_volume(map, entity) => {
                if matches!(entity.data(), EntityData::Inside {path,..} if path.to_string().starts_with("LevelConnectors"))
                {
                    (K::Other, F::NavVolume, Icon::only(M::LevelConnector))
                } else {
                    model = Some(map.name().to_owned());
                    (K::Other, F::NavVolume, Icon::only(M::Part))
                }
            }
            E::Navmesh if nav.is_some() => {
                model = nav.cloned();
                (K::Other, F::Navmesh, Icon::only(M::Part))
            }
            E::Navmesh if matches!(entity.data(),EntityData::Inside{path,..} if path.to_string().starts_with("LevelConnectors")) => {
                (K::Other, F::Navmesh, Icon::only(M::LevelConnector))
            }
            _ => return None,
        };
        let pose = places.root_local_transform(id).ok()?;
        let place = Transform::new(pose.position, pose.rotation, pose.scale);
        let groups = if entity.kind() == E::Part { draw_groups(map, id) } else { DrawGroups::default() };
        Some(Self {
            map: map.id(),
            id,
            name: String::new(),
            kind,
            filter,
            model,
            character: None,
            pose: None,
            masks: None,
            region,
            icon,
            world,
            place,
            groups: Arc::new(groups),
            shadows,
            hit_filter,
            scene_sub,
            light,
            fog,
        })
    }
}

/// Turn the saved independent filters into the exact render mask. Unrelated bits (grids, tools) stay on.
pub(super) fn filters(settings: &MapEditorSettings) -> RenderFilter {
    use RenderFilter as F;
    let mut mask = F::All;
    for (bit, show) in [
        (F::MapPiece, settings.MapEditor_BasicFilter_MapPiece),
        (F::Object, settings.MapEditor_BasicFilter_Object),
        (F::Character, settings.MapEditor_BasicFilter_Character),
        (F::DummyEnemy, settings.MapEditor_BasicFilter_DummyEnemy),
        (F::DummyAsset, settings.MapEditor_BasicFilter_DummyAsset),
        (F::Region, settings.MapEditor_BasicFilter_Region),
        (F::Light, settings.MapEditor_BasicFilter_Light),
        (F::LightProbe, settings.MapEditor_BasicFilter_Light),
        (F::Collision, settings.MapEditor_BasicFilter_Collision),
        (F::ConnectCollision, settings.MapEditor_BasicFilter_ConnectCollision),
        (F::ObjectCollision, settings.MapEditor_BasicFilter_ObjectCollision),
        (F::Navmesh, settings.MapEditor_BasicFilter_Navmesh),
        (F::NavVolume, settings.MapEditor_BasicFilter_NavVolume),
        (F::Grass, settings.MapEditor_BasicFilter_Grass),
        (F::EdgePoint, settings.MapEditor_BasicFilter_EdgePoint),
        (F::Wall, settings.MapEditor_BasicFilter_Wall),
        (F::SpeedTree, settings.MapEditor_BasicFilter_SpeedTree),
        (F::AutoInvade, settings.MapEditor_BasicFilter_InvasionPoint),
        (F::MultiPlayerWall, settings.MapEditor_BasicFilter_MultiPlayerWall),
        (F::MapLimit, settings.MapEditor_BasicFilter_MapLimit),
        (F::FogVolume, settings.MapEditor_BasicFilter_FogVolume),
    ] {
        if !show {
            mask.0 &= !bit.0
        }
    }
    mask
}
