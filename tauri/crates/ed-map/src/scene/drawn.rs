//! What an object of a map is drawn as. It is only a description, which can be compared with what is there already. C#: the
//! `Assign…Drawable` methods of `MsbEntity`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ed_preview::composition::{is_composite, Appearance, Characters};
use sb_contract::{Project, ProjectType, Result};
use sb_fields::Value;
use sb_io::Matrix4x4;
use sb_maps::meta::MapData;
use sb_project::locators::{asset_map_id, models, ResourceDescriptor};
use sb_project::project_model::{AliasType, ProjectModel};
use sb_render::debug_primitives::{light_shape, Marker};
use sb_render::scene_pipeline::{LightKind, RenderMode};
use sb_settings::{HavokCollisionType, RenderFilter, Settings};
use sb_viewport::{DrawGroups, ObjectKind};

use super::groups::groups_of;
use crate::companion_banks::PrefabMember;
use crate::dressing::fog::{fog_of, FogOfBox};
use crate::dressing::grass::{grass_of, has_grass, GrassOfPart};
use crate::entities::{find_field, Places, Role};
use crate::generators::generator_model;
use crate::havok_banks::{visible_layers, HavokFiles, Layer};
use crate::session::{EntityKind, FileKind, OpenMap};

/// Something of a map that can be seen
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    pub shape: Shape,
    pub world: Matrix4x4,
    /// Which filter shows it
    pub filter: RenderFilter,
    pub groups: Option<Arc<DrawGroups>>,
    pub shadow: Shadow,
    /// Of a collision part, which can be coloured by it
    pub hit_filter: Option<i32>,
    /// For boxes that select only some kinds
    pub kind: ObjectKind,
    pub dress: Dress,
}

/// What an object can show beside itself
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Dress {
    pub grass: Option<GrassOfPart>,
    /// The model of a collision or an object of Sekiro, which can have ledges and walls
    pub model: Option<String>,
    pub fog: Option<FogOfBox>,
}

/// It needs other meshes when this changes, and otherwise the ones it has can be changed.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Marker(MarkerShape),
    Model {
        asset: ResourceDescriptor,
        /// Which parts of the model are shown
        masks: Option<Vec<bool>>,
        /// In place of a model without meshes
        instead: MarkerShape,
        collision: Option<ResourceDescriptor>,
    },
    /// The player and human characters are put together from parts
    Composite {
        appearance: Arc<Appearance>,
        instead: MarkerShape,
    },
    /// The Duskbloods: the assets that an asset is made of
    Prefab {
        members: Vec<Member>,
        marker: MarkerShape,
    },
    Collision {
        layers: Vec<ResourceDescriptor>,
    },
    ConnectCollision(ResourceDescriptor),
    /// Of the games before Dark Souls III
    Navmesh(ResourceDescriptor),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub model: Option<ResourceDescriptor>,
    pub collision: Option<ResourceDescriptor>,
    /// Where it is in the prefab
    pub place: Matrix4x4,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkerShape {
    pub marker: Marker,
    pub fill: Option<Marker>,
    /// Its sides are always seen, not only while it is selected
    pub is_filled: bool,
    /// Its size, such as that of a light
    pub size: Matrix4x4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shadow {
    pub casts: bool,
    pub receives: bool,
}

impl MarkerShape {
    const fn new(marker: Marker, fill: Option<Marker>, is_filled: bool) -> Self {
        Self { marker, fill, is_filled, size: Matrix4x4::IDENTITY }
    }

    /// For a part without a model
    const PART: Self = Self::new(Marker::Part, Some(Marker::PartFill), true);
    const ENEMY: Self = Self::new(Marker::Enemy, Some(Marker::EnemyFill), true);
    const INTERACTABLE: Self = Self::new(Marker::Interactable, Some(Marker::InteractableFill), true);
    const PLAYER: Self = Self::new(Marker::Player, Some(Marker::PlayerFill), true);
    const TREE: Self = Self::new(Marker::SpeedTree, None, false);
}

/// Finds what an asset is made of. It reads files, so it is kept.
pub type FindPrefab<'a> = &'a dyn Fn(&ProjectModel, &str) -> Arc<[PrefabMember]>;

/// What the objects of a map are read with
struct Reader<'a> {
    project: &'a Project,
    model: &'a ProjectModel,
    settings: Arc<Settings>,
    data: &'a MapData,
    /// The files of the map's collision, without those that were removed. Empty when they aren't loaded.
    collisions: HashSet<String>,
    layers: Vec<Layer>,
    places: Places<'a>,
    map: &'a OpenMap,
    prefab: FindPrefab<'a>,
    characters: Characters<'a>,
    /// By the row of `CharaInitParam`
    appearances: RefCell<HashMap<i32, Arc<Appearance>>>,
}

/// All of a map that is drawn, in its order
pub fn read_drawn(project: &Project, map: &OpenMap, prefab: FindPrefab) -> Result<Vec<(u32, Drawn)>> {
    let model = project.parts.get::<ProjectModel>()?;
    let collisions = project.parts.get::<HavokFiles>()?.of(map.id(), FileKind::Collision);
    let reader = Reader {
        project,
        model,
        settings: project.shared.get::<Settings>(),
        data: project.parts.get()?,
        collisions: collisions.map(|file| file_stem(file.name())).collect(),
        layers: visible_layers(project)?,
        places: Places::of(project, map),
        map,
        prefab,
        characters: Characters::of(project)?,
        appearances: RefCell::default(),
    };
    let map_assets = asset_map_id(model, map.name()).unwrap_or_else(|| map.name().to_owned());
    let read = |id: &u32| Some((*id, reader.read(*id, &map_assets).ok()??));
    Ok(map.objects().iter().filter_map(read).collect())
}

impl Reader<'_> {
    fn game(&self) -> ProjectType {
        self.model.descriptor.project_type
    }

    /// `None` for what isn't drawn, such as an event
    fn read(&self, id: u32, map: &str) -> Result<Option<Drawn>> {
        let entity = self.map.entity(id)?;
        let role = entity.role();
        let (kind, seen_as) = (entity.kind(), object_kind(entity.kind(), role));
        if !kind.has_transform() {
            return Ok(None);
        }
        let Some((shape, filter)) = self.shape(id, kind, role, map) else { return Ok(None) };
        let groups = groups_of(self.map, id).map(|found| {
            let groups = DrawGroups {
                groups: found.groups.draw,
                map: Some(self.map.id().0),
                zero_groups_hidden: false,
                is_character: role.is_some_and(Role::is_character),
            };
            Arc::new(groups)
        });
        let hit_filter = (role == Some(Role::Collision)).then(|| self.integer(id, "HitFilterID")).flatten();
        let world = self.places.world_matrix(id)?;
        let shadow = match kind {
            EntityKind::Part if self.settings.viewport.Viewport_Shadows_Use_Msb_Flags => shadow_of(self.map, id),
            _ => Shadow { casts: true, receives: true },
        };
        let dress = self.dress(id, kind, role);
        Ok(Some(Drawn { shape, world, filter, groups, shadow, hit_filter, kind: seen_as, dress }))
    }

    fn dress(&self, id: u32, kind: EntityKind, role: Option<Role>) -> Dress {
        let is_part = kind == EntityKind::Part && has_grass(self.game());
        let has_ledges =
            self.game() == ProjectType::SDT && matches!(role, Some(Role::Collision | Role::Asset | Role::DummyAsset));
        Dress {
            grass: is_part.then(|| grass_of(&self.places, self.model, self.map, id)).flatten(),
            model: has_ledges.then(|| self.map_model(id)).flatten(),
            fog: (kind == EntityKind::FogVolume).then(|| fog_of(&self.places, id)).flatten(),
        }
    }

    fn shape(&self, id: u32, kind: EntityKind, role: Option<Role>, map: &str) -> Option<(Shape, RenderFilter)> {
        let marker =
            |marker, fill, is_filled, filter| Some((Shape::Marker(MarkerShape::new(marker, fill, is_filled)), filter));
        match kind {
            EntityKind::Part => self.part(id, role, map),
            EntityKind::Region => {
                let (line, fill) = region_marker(&self.text(id, "Shape")?)?;
                marker(line, Some(fill), false, RenderFilter::Region)
            }
            EntityKind::Light => self.light(id),
            EntityKind::DS2Generator => {
                let model = self.map_model(id).filter(|model| !model.is_empty())?;
                Some((self.character(id, &model), RenderFilter::Character))
            }
            EntityKind::DS2EventLocation => marker(Marker::BoxRegion, None, false, RenderFilter::Region),
            EntityKind::AutoInvadePoint => marker(Marker::AutoInvadePoint, None, false, RenderFilter::AutoInvade),
            EntityKind::MultiPlayerWall => {
                marker(Marker::MultiplayerWall, Some(Marker::MultiplayerWallFill), true, RenderFilter::MultiPlayerWall)
            }
            EntityKind::MapLimitEdge => {
                marker(Marker::MapLimit, Some(Marker::MapLimitFill), true, RenderFilter::MapLimit)
            }
            EntityKind::FogVolume => {
                marker(Marker::FogVolume, Some(Marker::FogVolumeFill), false, RenderFilter::FogVolume)
            }
            _ => None,
        }
    }

    fn part(&self, id: u32, role: Option<Role>, map: &str) -> Option<(Shape, RenderFilter)> {
        let model = self.map_model(id)?;
        if model.is_empty() && role != Some(Role::Player) {
            return Some((Shape::Marker(MarkerShape::PART), RenderFilter::Object));
        }
        let file = || models::map_asset_name(self.model, map, &model);
        Some(match role? {
            Role::MapPiece => {
                let asset = models::map_piece(self.model, map, &file()?);
                // C# draws nothing for one without a file. So it can still be found
                (self.model(id, asset, MarkerShape::PART, None), RenderFilter::MapPiece)
            }
            Role::Enemy => (self.character(id, &model), RenderFilter::Character),
            Role::DummyEnemy => (self.character(id, &model), RenderFilter::DummyEnemy),
            Role::Player => (Shape::Marker(MarkerShape::PLAYER), RenderFilter::Character),
            Role::Asset => self.asset(id, &model),
            Role::DummyAsset => (self.asset(id, &model).0, RenderFilter::DummyAsset),
            Role::PrefabAsset => {
                let marker = MarkerShape::new(Marker::Part, Some(Marker::PartFill), false);
                let members = (self.prefab)(self.model, &model).iter().map(|member| self.member(member)).collect();
                (Shape::Prefab { members, marker }, RenderFilter::Object)
            }
            Role::Collision => (Shape::Collision { layers: self.collision(map, &file()?) }, RenderFilter::Collision),
            Role::ConnectCollision => {
                let asset = models::connect_collision(self.model, map, &file()?)?;
                (Shape::ConnectCollision(asset), RenderFilter::ConnectCollision)
            }
            Role::Navmesh => (Shape::Navmesh(models::nvm(self.model, map, &file()?)?), RenderFilter::Navmesh),
            _ => return None,
        })
    }

    fn model(
        &self,
        id: u32,
        asset: ResourceDescriptor,
        instead: MarkerShape,
        collision: Option<ResourceDescriptor>,
    ) -> Shape {
        let masks = self.settings.viewport.Viewport_Enable_Model_Masks;
        let masks = masks.then(|| self.places.model_masks(self.game(), id)).flatten();
        Shape::Model { asset, masks, instead, collision }
    }

    fn character(&self, id: u32, model: &str) -> Shape {
        if is_composite(model) && self.settings.map_editor.MapEditor_Enable_Character_Composition {
            let row = self.integer(id, "CharaInitID").or_else(|| self.integer(id, "CharaInitParamId"));
            let row = row.unwrap_or(-1);
            let mut appearances = self.appearances.borrow_mut();
            let appearance =
                appearances.entry(row).or_insert_with(|| Arc::new(self.characters.of_row(row, None))).clone();
            return Shape::Composite { appearance, instead: MarkerShape::ENEMY };
        }
        let has_tag = |tag| self.has_tag(AliasType::Characters, model, tag);
        if has_tag("character_placeholder") {
            return Shape::Marker(MarkerShape::ENEMY);
        }
        if has_tag("interactable_placeholder") {
            return Shape::Marker(MarkerShape::INTERACTABLE);
        }
        self.model(id, models::character(self.model, model), MarkerShape::ENEMY, None)
    }

    fn asset(&self, id: u32, model: &str) -> (Shape, RenderFilter) {
        let is_tree = self.data.speed_trees.contains(model);
        if is_tree && !self.can_read_trees() {
            return (Shape::Marker(MarkerShape::TREE), RenderFilter::SpeedTree);
        }
        if !is_tree && self.has_tag(AliasType::Assets, model, "asset_placeholder") {
            return (Shape::Marker(MarkerShape::PART), RenderFilter::Object);
        }
        let asset = models::object(self.model, model);
        let collision = self.asset_collision(model);
        match is_tree {
            true => (self.model(id, asset, MarkerShape::TREE, collision), RenderFilter::SpeedTree),
            false => (self.model(id, asset, MarkerShape::PART, collision), RenderFilter::Object),
        }
    }

    fn can_read_trees(&self) -> bool {
        matches!(self.game(), ProjectType::ER | ProjectType::NR)
    }

    /// That of assets is only loaded while its filter shows it
    fn asset_collision(&self, model: &str) -> Option<ResourceDescriptor> {
        let settings = &self.settings.map_editor;
        if !settings.MapEditor_ModelLoad_Collisions || !settings.MapEditor_BasicFilter_ObjectCollision {
            return None;
        }
        let layer = self.layers.first().copied().unwrap_or(Layer::Low);
        let asset = models::placed_object_collision(self.model, model, layer_type(layer))?;
        let file = asset.container(self.model)?;
        self.model.files.fs().exists(&file).then_some(asset)
    }

    fn member(&self, member: &PrefabMember) -> Member {
        let is_unread_tree = self.data.speed_trees.contains(&member.model) && !self.can_read_trees();
        Member {
            model: (!is_unread_tree).then(|| models::object(self.model, &member.model)),
            collision: self.asset_collision(&member.model),
            place: member.place,
        }
    }

    /// The files of a collision in the layers that are shown. Some games have only one for all.
    fn collision(&self, map: &str, name: &str) -> Vec<ResourceDescriptor> {
        let is_removed = |asset: &ResourceDescriptor| {
            let name = asset.virtual_path.as_deref().map(file_stem).unwrap_or_default();
            !self.collisions.is_empty() && !self.collisions.contains(&name)
        };
        let of = |layer: Layer| models::map_collision(self.model, map, name, layer_type(layer));
        let mut found: Vec<ResourceDescriptor> = Vec::new();
        for asset in self.layers.iter().filter_map(|layer| of(*layer)) {
            if !found.contains(&asset) && !is_removed(&asset) {
                found.push(asset);
            }
        }
        if found.is_empty() {
            // It still has to be there to be selected
            found.extend(of(Layer::Low));
        }
        found
    }

    fn light(&self, id: u32) -> Option<(Shape, RenderFilter)> {
        let kind = match self.map.value(id, "Type").ok()? {
            Value::Enum(kind) => match kind.value {
                0 => LightKind::Directional,
                1 => LightKind::Point,
                2 => LightKind::Spot,
                _ => return None,
            },
            _ => return None,
        };
        let number = |name| match self.map.value(id, name) {
            Ok(Value::F32(number)) => number,
            _ => 0.0,
        };
        // Game mode lights the map, so only the place of the light is shown there
        let (marker, size) = if RenderMode::of(&self.settings.viewport) == RenderMode::Game {
            (Marker::LightPlace(kind), Matrix4x4::IDENTITY)
        } else {
            let size = light_shape(kind, number("Radius"), number("HorizontalFov"), number("VerticalFov"));
            (Marker::Light(kind), size)
        };
        let marker = MarkerShape { marker, fill: Some(Marker::LightFill), is_filled: false, size };
        Some((Shape::Marker(marker), RenderFilter::Light))
    }

    /// The model that an object is of, empty if it has none yet. `None` for what never has one.
    fn map_model(&self, id: u32) -> Option<String> {
        match self.places.property(id, "ModelName") {
            Some(Value::String(name)) => Some(name),
            _ if self.map.entity(id).ok()?.kind() == EntityKind::DS2Generator => generator_model(self.project, id),
            _ => self.map.fields(id)?.object_type().field("ModelName").map(|_| String::new()),
        }
    }

    fn integer(&self, id: u32, name: &str) -> Option<i32> {
        self.places.property(id, name)?.as_integer()?.try_into().ok()
    }

    /// What a field holds: the name of the type of what is in it
    fn text(&self, id: u32, name: &str) -> Option<String> {
        match self.places.property(id, name)? {
            Value::Object(object) => object.ty.name.rsplit('+').next().map(str::to_owned),
            _ => None,
        }
    }

    fn has_tag(&self, aliases: AliasType, model: &str, tag: &str) -> bool {
        let list = self.model.aliases.list(aliases);
        list.iter().any(|alias| alias.id == model && alias.tags.iter().any(|own| own == tag))
    }
}

/// Whether a part casts and receives the shadow of the sun (`RefreshShadowFlags`). Elden Ring has a byte that says whether the one
/// after it counts.
pub(super) fn shadow_of(map: &OpenMap, id: u32) -> Shadow {
    let flag = |name: &str| {
        let object = map.fields(id)?;
        match find_field(object, name)?.get(object).ok()? {
            Value::Bool(flag) => Some(flag),
            Value::U8(number) => Some(number != 0),
            Value::I8(number) => Some(number != 0),
            Value::I32(number) => Some(number != 0),
            _ => None,
        }
    };
    let overridden = |set: &str, value: &str, usual: bool| {
        let is_set = flag(set)?;
        Some(if is_set { flag(value).unwrap_or(usual) } else { usual })
    };
    let source = overridden("OverrideDirLightShadowSrc", "IsDirLightShadowSrc", true);
    let source = source.or_else(|| flag("IsShadowSrc")).or_else(|| flag("ShadowSource")).unwrap_or(true);
    let only = overridden("OverrideShadowOnly", "IsShadowOnly", false);
    let only = only.or_else(|| flag("IsShadowOnly")).unwrap_or(false);
    let receives = overridden("OverrideShadowDest", "IsShadowDest", true);
    let receives = receives.or_else(|| flag("IsShadowDest")).or_else(|| flag("ShadowDest")).unwrap_or(true);
    Shadow { casts: source || only, receives }
}

/// `h30_00_00_00_000100` of `map/m30_00_00_00/hit/hi/h30_00_00_00_000100.hkx.dcx`
pub fn file_stem(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.split('.').next().unwrap_or(name).to_ascii_lowercase()
}

fn layer_type(layer: Layer) -> HavokCollisionType {
    match layer {
        Layer::Low => HavokCollisionType::Low,
        Layer::High => HavokCollisionType::High,
        Layer::FallProtection => HavokCollisionType::FallProtection,
    }
}

/// The marker of a region by its shape, and its sides, which are shown while it is selected
fn region_marker(shape: &str) -> Option<(Marker, Marker)> {
    Some(match shape {
        "Box" | "Rectangle" => (Marker::BoxRegion, Marker::BoxRegionFill),
        "Sphere" => (Marker::SphereRegion, Marker::SphereRegionFill),
        "Cylinder" | "Circle" => (Marker::CylinderRegion, Marker::CylinderRegionFill),
        "Point" | "Composite" => (Marker::PointRegion, Marker::PointRegionFill),
        _ => return None,
    })
}

fn object_kind(kind: EntityKind, role: Option<Role>) -> ObjectKind {
    match (kind, role) {
        (EntityKind::Region, _) => ObjectKind::Region,
        (EntityKind::Light, _) => ObjectKind::Light,
        (_, Some(Role::MapPiece)) => ObjectKind::MapPiece,
        (_, Some(Role::Asset | Role::DummyAsset | Role::PrefabAsset)) => ObjectKind::Asset,
        (_, Some(Role::Enemy | Role::DummyEnemy)) => ObjectKind::Enemy,
        (_, Some(Role::Player)) => ObjectKind::Player,
        (_, Some(Role::Collision | Role::ConnectCollision)) => ObjectKind::Collision,
        _ => ObjectKind::Other,
    }
}
