//! What is in the scene of a viewport: the model as it was last written, its bones and dummies, and its collision

use std::collections::HashMap;
use std::sync::Arc;

use sb_assets::flver::flver2::Flver2;
use sb_contract::DocId;
use sb_io::{Matrix4x4, Vector3};
use sb_render::collision::CollisionResource;
use sb_render::debug_primitives::{Marker, Markers, PrimitiveProxy};
use sb_render::mesh_proxies::{MeshLook, MeshProxy, MeshScene, MeshSource, ModelFilter};
use sb_render::resources::{Handle, Kind, Kinds, LoadOptions, Names, Pool};
use sb_render::scene_core::{RenderSet, SelectableId};
use sb_render::viewport_host::Stage;
use sb_settings::{RenderFilter, Settings};
use sb_viewport::BoundingBox;

use super::picture::{Collision, Picture};
use super::resources::Written;
use crate::model_core::pose::Placed;
use crate::model_core::ObjectKind;

pub(super) struct Shown {
    scene: Arc<MeshScene>,
    overlay: Arc<MeshScene>,
    markers: Markers,
    /// The model that all of this is of
    model: Option<DocId>,
    /// Bones and dummies
    placed: HashMap<u32, Thing<PrimitiveProxy>>,
    pub meshes: Option<Meshes>,
    collision: Option<(Collision, Thing<MeshProxy>)>,
}

/// What is drawn for an object, and how that was last
struct Thing<P> {
    proxy: P,
    look: Look,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Look {
    world: Matrix4x4,
    is_visible: bool,
    is_selected: bool,
}

const UNSEEN: Look = Look { world: Matrix4x4::IDENTITY, is_visible: false, is_selected: false };

/// The meshes of a model that was written into memory, by their objects
pub(super) struct Meshes {
    things: HashMap<u32, Thing<MeshProxy>>,
    /// What it was written from, or something that is drawn the same
    pub flver: Arc<Flver2>,
    pub ids: Vec<u32>,
    /// After what is drawn from it
    _written: Written,
}

impl Meshes {
    fn new(scene: &Arc<MeshScene>, written: Written, flver: Arc<Flver2>, ids: Vec<u32>) -> Self {
        let thing = |(index, id): (usize, &u32)| {
            let look = MeshLook {
                visible: false,
                filter: RenderFilter::Meshes,
                selects: Some(SelectableId(u64::from(*id))),
                ..Default::default()
            };
            let proxy = MeshProxy::new(scene, [MeshSource::resource(&written.handle)], look);
            proxy.change_source(0, |look| look.filter = ModelFilter { only: Some(index), ..Default::default() });
            (*id, Thing { proxy, look: UNSEEN })
        };
        Self { things: ids.iter().enumerate().map(thing).collect(), flver, ids, _written: written }
    }

    pub fn has(&self, object: u32) -> bool {
        self.things.contains_key(&object)
    }
}

impl Thing<MeshProxy> {
    fn show(&mut self, look: Look) {
        if self.look != look {
            self.look = look;
            self.proxy.change(|mesh| {
                (mesh.world, mesh.visible, mesh.selected) = (look.world, look.is_visible, look.is_selected);
            });
        }
    }
}

impl Thing<PrimitiveProxy> {
    fn show(&mut self, look: Look) {
        if self.look != look {
            self.look = look;
            self.proxy.change(|marker| {
                (marker.world, marker.visible, marker.selected) = (look.world, look.is_visible, look.is_selected);
            });
        }
    }
}

/// Where things are other than the project says
#[derive(Default)]
pub(super) struct Moved<'a> {
    /// With the bones and dummies as they are while they are dragged
    pub rig: Option<&'a Flver2>,
    /// What has moved each mesh since it was written, in the space of the model
    pub meshes: Option<&'a HashMap<u32, Matrix4x4>>,
}

impl Shown {
    pub fn new(stage: &Stage) -> Self {
        Self {
            scene: stage.scene.clone(),
            overlay: stage.overlay.clone(),
            markers: Markers::new(&stage.card.resources),
            model: None,
            placed: HashMap::new(),
            meshes: None,
            collision: None,
        }
    }

    pub fn clear(&mut self) {
        (self.model, self.meshes, self.collision) = (None, None, None);
        self.placed.clear();
    }

    /// Replaces the meshes in the same picture
    pub fn set_meshes(&mut self, written: Written, flver: Arc<Flver2>, ids: Vec<u32>) {
        self.meshes = Some(Meshes::new(&self.scene, written, flver, ids));
    }

    /// Makes the scene as the project is, but for the meshes, which come later
    pub fn update(&mut self, picture: &Picture, moved: &Moved, settings: &Settings, pool: &Pool) {
        if self.model != Some(picture.model) {
            self.clear();
            self.model = Some(picture.model);
        }
        let display = Matrix4x4::from_quaternion(picture.display);
        let look = |id: &u32, world: Matrix4x4| match picture.objects.get(id) {
            Some(object) => Look { world, is_visible: !object.is_hidden, is_selected: object.is_selected },
            None => UNSEEN,
        };

        let rig = moved.rig.unwrap_or(&picture.flver);
        let nodes = picture.nodes.iter().enumerate().map(|(index, id)| (*id, Placed::Node(index), Marker::Bone));
        let dummies = picture.dummies.iter().enumerate().map(|(index, id)| (*id, Placed::Dummy(index), Marker::Dummy));
        self.placed.retain(|id, _| picture.objects.contains_key(id));
        for (id, placed, marker) in nodes.chain(dummies) {
            let Some(world) = placed.world_matrix(rig, picture.display) else { continue };
            if !self.placed.contains_key(&id) {
                let set = |set| match set {
                    RenderSet::Scene => &self.scene,
                    RenderSet::Overlay => &self.overlay,
                };
                let selects = Some(SelectableId(u64::from(id)));
                let added = self.markers.add(set, marker, &settings.viewport, &settings.graphics, |look| {
                    (look.selects, look.visible) = (selects, false);
                });
                // Without room on the graphics card it isn't shown, as everything else then
                let Ok(proxy) = added else { return };
                self.placed.insert(id, Thing { proxy, look: UNSEEN });
            }
            if let Some(thing) = self.placed.get_mut(&id) {
                thing.show(look(&id, world));
            }
        }

        for (id, thing) in self.meshes.iter_mut().flat_map(|meshes| &mut meshes.things) {
            let offset = moved.meshes.and_then(|moved| moved.get(id)).copied().unwrap_or(Matrix4x4::IDENTITY);
            thing.show(look(id, offset * display));
        }

        let collision = picture.collision.as_ref().filter(|_| settings.model_editor.ModelEditor_ModelLoad_Collisions);
        if self.collision.as_ref().map(|(shown, _)| shown) != collision {
            self.collision = collision.map(|new| (new.clone(), self.load_collision(new, pool)));
        }
        if let Some((collision, thing)) = &mut self.collision {
            thing.show(look(&collision.object, collision.place * display));
        }
    }

    fn load_collision(&self, collision: &Collision, pool: &Pool) -> Thing<MeshProxy> {
        let name = collision.resource.name();
        let handle: Handle<CollisionResource> = pool.find(&name);
        let look = MeshLook {
            visible: false,
            filter: RenderFilter::Collision,
            selects: Some(SelectableId(u64::from(collision.object))),
            ..Default::default()
        };
        let proxy = MeshProxy::new(&self.scene, [MeshSource::resource(&handle)], look);
        // The binder can also have cloth and animations
        let options = LoadOptions {
            kinds: Kinds::of(Kind::Collision),
            only: Some(Names::from_iter([&name])),
            job: Some("Collisions".to_owned()),
            ..Default::default()
        };
        pool.load_asset::<CollisionResource>(&collision.resource, &options);
        Thing { proxy, look: UNSEEN }
    }

    /// What a camera that looks for these should show
    pub fn framing(&self, objects: &[u32]) -> Option<BoundingBox> {
        objects.iter().filter_map(|object| self.framing_of(*object)).reduce(BoundingBox::combine)
    }

    fn framing_of(&self, object: u32) -> Option<BoundingBox> {
        if let Some(thing) = self.placed.get(&object) {
            return Some(thing.proxy.framing().transform(&thing.look.world));
        }
        self.mesh(object)?.bounds()
    }

    fn mesh(&self, object: u32) -> Option<&MeshProxy> {
        if let Some((_, thing)) = self.collision.as_ref().filter(|(collision, _)| collision.object == object) {
            return Some(&thing.proxy);
        }
        self.meshes.as_ref()?.things.get(&object).map(|thing| &thing.proxy)
    }

    /// The whole model: its meshes, or without any its bones and dummies
    pub fn bounds(&self) -> Option<BoundingBox> {
        let meshes = self.meshes.iter().flat_map(|meshes| meshes.things.values());
        let bounds = meshes.filter_map(|thing| thing.proxy.bounds()).reduce(BoundingBox::combine);
        bounds.or_else(|| {
            let placed = self.placed.values();
            placed.map(|thing| thing.proxy.framing().transform(&thing.look.world)).reduce(BoundingBox::combine)
        })
    }

    /// The middle of what is drawn for an object
    pub fn middle(&self, object: u32) -> Option<Vector3> {
        match self.placed.get(&object) {
            Some(thing) => Some(thing.proxy.bounds().center()),
            None => Some(self.mesh(object)?.bounds()?.center()),
        }
    }

    /// Where a bone or dummy is drawn
    #[cfg(test)]
    pub fn place(&self, object: u32) -> Option<Vector3> {
        self.placed.get(&object).map(|thing| thing.look.world.translation())
    }

    #[cfg(test)]
    pub fn kinds(&self) -> [usize; 3] {
        let meshes = self.meshes.as_ref().map_or(0, |meshes| meshes.things.len());
        [self.placed.len(), meshes, usize::from(self.collision.is_some())]
    }
}

/// What the renderer calls an object, for boxes that select only some
pub(super) fn viewport_kind(kind: ObjectKind) -> sb_viewport::ObjectKind {
    match kind {
        ObjectKind::Mesh => sb_viewport::ObjectKind::Mesh,
        _ => sb_viewport::ObjectKind::Other,
    }
}
