//! What is in the scene of a viewport: the meshes and markers of the objects

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ed_preview::composition::Appearance;
use parking_lot::Mutex;
use sb_contract::ProjectType;
use sb_io::{Matrix4x4, Vector3};
use sb_project::locators::ResourceDescriptor;
use sb_render::collision::{hit_filter_color, CollisionResource, NavmeshResource};
use sb_render::debug_primitives::{Marker, Markers, Primitive, PrimitiveProxy};
use sb_render::flver_model::ModelResource;
use sb_render::fog::FogBox;
use sb_render::lighting::LightmapBinding;
use sb_render::mesh_proxies::{MeshLook, MeshProxy, MeshScene, MeshSource, ModelFilter};
use sb_render::resources::Resources;
use sb_render::scene_core::{RenderSet, SceneResources, SelectableId};
use sb_render::viewport_host::{Stage, ViewportHandle};
use sb_settings::{RenderFilter, Settings};
use sb_viewport::{BoundingBox, DrawGroups, ObjectKind};

use super::drawn::{Drawn, MarkerShape, Shadow, Shape};
use super::dress::{Asked, Made, Maker, Wanted, Worn};

pub(super) struct Shown {
    scene: Arc<MeshScene>,
    overlay: Arc<MeshScene>,
    card: Arc<SceneResources>,
    markers: Markers,
    game: ProjectType,
    things: HashMap<u32, Thing>,
    /// That of all boxes of fog
    fog: Option<Arc<Primitive>>,
    /// The objects whose models were loaded or unloaded
    arrived: Arc<Arrived>,
}

/// It is told on the thread that loads
struct Arrived {
    objects: Mutex<HashSet<u32>>,
    viewport: ViewportHandle,
}

/// What is there for an object
struct Thing {
    drawn: Drawn,
    meshes: Vec<Piece>,
    lines: Vec<Line>,
    /// In place of a model that has nothing to show
    instead: Vec<Line>,
    dress: Worn,
    seen: Seen,
    light: PartLight,
}

/// What lights a part differently from the others
#[derive(Clone, Default)]
pub(super) struct PartLight {
    /// The number of its lighting, 0 for that of the view
    pub set: u8,
    pub lightmaps: Option<Arc<LightmapBinding>>,
}

impl PartialEq for PartLight {
    fn eq(&self, other: &Self) -> bool {
        let pointer = |light: &Self| light.lightmaps.as_ref().map(Arc::as_ptr);
        (self.set, pointer(self)) == (other.set, pointer(other))
    }
}

struct Piece {
    proxy: MeshProxy,
    /// In the object, for one that is put together from others
    place: Matrix4x4,
}

struct Line {
    proxy: PrimitiveProxy,
    is_seen: LineSeen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineSeen {
    Always,
    WhileSelected,
}

/// How an object is seen now, but for its shape
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Seen {
    pub world: Matrix4x4,
    pub is_visible: bool,
    pub is_selected: bool,
    pub groups: Option<Arc<DrawGroups>>,
    shadow: Shadow,
    color: Option<[f32; 4]>,
}

/// What the user does with the objects in the editor
pub(super) struct State<'a> {
    pub hidden: &'a HashSet<u32>,
    pub selected: &'a HashSet<u32>,
    /// Where objects are while they are dragged
    pub moved: Option<&'a HashMap<u32, Matrix4x4>>,
}

/// A character that is put together from parts, whose meshes are made without anything of the scene locked
pub(super) struct Composite {
    pub object: u32,
    pub appearance: Arc<Appearance>,
    pub look: MeshLook,
}

impl Seen {
    fn of(id: u32, drawn: &Drawn, state: &State, settings: &Settings, game: ProjectType) -> Self {
        let moved = state.moved.and_then(|moved| moved.get(&id));
        Self {
            world: moved.copied().unwrap_or(drawn.world),
            is_visible: !state.hidden.contains(&id),
            is_selected: state.selected.contains(&id),
            groups: drawn.groups.clone(),
            shadow: drawn.shadow,
            color: drawn.hit_filter.and_then(|filter| hit_filter_color(&settings.viewport, game, filter)),
        }
    }

    fn mesh_look(&self, object: u32, filter: RenderFilter, place: Matrix4x4) -> MeshLook {
        MeshLook {
            world: place * self.world,
            visible: self.is_visible,
            filter,
            groups: self.groups.clone(),
            selects: Some(SelectableId(u64::from(object))),
            selected: self.is_selected,
            casts_shadow: self.shadow.casts,
            receives_shadow: self.shadow.receives,
            collision_color: self.color,
            ..Default::default()
        }
    }
}

impl Piece {
    fn show(&self, seen: &Seen) {
        self.proxy.change(|look| {
            look.world = self.place * seen.world;
            (look.visible, look.selected) = (seen.is_visible, seen.is_selected);
            look.groups.clone_from(&seen.groups);
            (look.casts_shadow, look.receives_shadow) = (seen.shadow.casts, seen.shadow.receives);
            look.collision_color = seen.color;
        });
    }
}

impl Piece {
    fn light(&self, light: &PartLight) {
        self.proxy.change(|look| {
            look.lighting_set = light.set;
            look.lightmaps.clone_from(&light.lightmaps);
        });
    }
}

impl Line {
    fn show(&self, seen: &Seen) {
        let is_visible = seen.is_visible && (self.is_seen == LineSeen::Always || seen.is_selected);
        self.proxy.change(|look| {
            (look.world, look.visible, look.selected) = (seen.world, is_visible, seen.is_selected);
            look.groups.clone_from(&seen.groups);
        });
    }
}

impl Thing {
    fn show(&mut self, seen: Seen) {
        if self.seen != seen {
            self.meshes.iter().for_each(|piece| piece.show(&seen));
            self.lines.iter().chain(&self.instead).for_each(|line| line.show(&seen));
            self.dress.show(&seen);
            self.seen = seen;
        }
    }

    fn bounds(&self) -> Option<BoundingBox> {
        let meshes = self.meshes.iter().filter_map(|piece| piece.proxy.bounds()).reduce(BoundingBox::combine);
        let line = || self.lines.first().or(self.instead.first()).map(|line| line.proxy.bounds());
        meshes.or_else(line)
    }
}

impl Shown {
    pub fn new(stage: &Stage) -> Self {
        Self {
            scene: stage.scene.clone(),
            overlay: stage.overlay.clone(),
            card: stage.card.resources.clone(),
            markers: Markers::new(&stage.card.resources),
            game: stage.options.game,
            things: HashMap::new(),
            fog: None,
            arrived: Arc::new(Arrived { objects: Mutex::default(), viewport: stage.viewport.clone() }),
        }
    }

    /// Makes the scene as the objects are. Returns those that were put into it or are something else now, whose files have to be
    /// loaded, and the characters that need a [mesh](Self::put_character).
    pub fn update<'a>(
        &mut self,
        objects: impl Iterator<Item = &'a (u32, Drawn)> + Clone,
        state: &State,
        settings: &Settings,
        resources: &Resources,
    ) -> (Vec<u32>, Vec<Composite>) {
        let there: HashSet<u32> = objects.clone().map(|(id, _)| *id).collect();
        self.things.retain(|id, _| there.contains(id));
        let (mut new, mut composites) = (Vec::new(), Vec::new());
        for (id, drawn) in objects {
            let seen = Seen::of(*id, drawn, state, settings, self.game);
            match self.things.get_mut(id) {
                Some(thing) if thing.drawn.shape == drawn.shape && thing.drawn.filter == drawn.filter => {
                    if thing.drawn != *drawn {
                        if thing.drawn.dress.fog != drawn.dress.fog {
                            thing.dress.set_fog(drawn.dress.fog.as_ref(), resources);
                            new.push(*id);
                        }
                        thing.drawn = drawn.clone();
                    }
                    thing.show(seen);
                }
                _ => {
                    if let Shape::Composite { appearance, .. } = &drawn.shape {
                        let look = seen.mesh_look(*id, drawn.filter, Matrix4x4::IDENTITY);
                        composites.push(Composite { object: *id, appearance: appearance.clone(), look });
                    }
                    // The old one stays in the scene until the new one is in it
                    let thing = self.make(*id, drawn, seen, settings, resources);
                    self.things.insert(*id, thing);
                    new.push(*id);
                }
            }
        }
        (new, composites)
    }

    fn make(&mut self, id: u32, drawn: &Drawn, seen: Seen, settings: &Settings, resources: &Resources) -> Thing {
        let mut thing = Thing {
            drawn: drawn.clone(),
            meshes: Vec::new(),
            lines: Vec::new(),
            instead: Vec::new(),
            dress: Worn::default(),
            seen,
            light: PartLight::default(),
        };
        if drawn.dress.fog.is_some() {
            if self.fog.is_none() {
                self.fog = FogBox::shape(&self.card).ok();
            }
            if let Some(shape) = &self.fog {
                thing.dress.add_fog(id, &self.scene, shape, &thing.seen);
                thing.dress.set_fog(drawn.dress.fog.as_ref(), resources);
            }
        }
        let pool = resources.default_pool();
        let model = |name: &str| MeshSource::resource(&pool.find::<ModelResource>(name));
        let collision = |name: &str| MeshSource::resource(&pool.find::<CollisionResource>(name));
        let filter = drawn.filter;
        let mut mesh = |source: MeshSource, filter: RenderFilter, place: Matrix4x4| {
            let look = thing.seen.mesh_look(id, filter, place);
            let arrived = self.arrived.clone();
            let proxy = MeshProxy::with_listener(&self.scene, [source], look, move || arrived.tell(id));
            thing.meshes.push(Piece { proxy, place });
        };
        let here = Matrix4x4::IDENTITY;
        match &drawn.shape {
            Shape::Marker(_) | Shape::Composite { .. } => {}
            Shape::Model { asset, collision: shape, .. } => {
                mesh(model(&asset.name()), filter, here);
                if let Some(shape) = shape {
                    mesh(collision(&shape.name()), RenderFilter::ObjectCollision, here);
                }
            }
            Shape::Prefab { members, .. } => {
                for member in members {
                    if let Some(asset) = &member.model {
                        mesh(model(&asset.name()), filter, member.place);
                    }
                    if let Some(asset) = &member.collision {
                        mesh(collision(&asset.name()), RenderFilter::ObjectCollision, member.place);
                    }
                }
            }
            Shape::Collision { layers } => layers.iter().for_each(|asset| mesh(collision(&asset.name()), filter, here)),
            Shape::ConnectCollision(asset) => {
                let pool = resources.connect_collision_pool();
                mesh(MeshSource::resource(&pool.find::<CollisionResource>(&asset.name())), filter, here);
            }
            Shape::Navmesh(asset) => {
                mesh(MeshSource::resource(&pool.find::<NavmeshResource>(&asset.name())), filter, here);
            }
        }
        if let (Shape::Model { masks: Some(masks), .. }, Some(piece)) = (&drawn.shape, thing.meshes.first()) {
            let masks = ModelFilter { masks: Some(masks.clone()), ..Default::default() };
            piece.proxy.change_source(0, |look| look.filter = masks);
        }
        if let Shape::Marker(marker) | Shape::Prefab { marker, .. } = &drawn.shape {
            thing.lines = self.lines(id, *marker, filter, &thing.seen, settings);
        }
        thing
    }

    fn lines(&self, id: u32, marker: MarkerShape, filter: RenderFilter, seen: &Seen, settings: &Settings) -> Vec<Line> {
        let fill = if marker.is_filled { LineSeen::Always } else { LineSeen::WhileSelected };
        let parts = [Some((marker.marker, LineSeen::Always)), marker.fill.map(|marker| (marker, fill))];
        let line = |(kind, is_seen): (Marker, LineSeen)| {
            let set = |set| match set {
                RenderSet::Scene => &self.scene,
                RenderSet::Overlay => &self.overlay,
            };
            let added = self.markers.add(set, kind, &settings.viewport, &settings.graphics, |look| {
                (look.selects, look.filter, look.visible) = (Some(SelectableId(u64::from(id))), filter, false);
                if kind == marker.marker {
                    look.shape = marker.size * look.shape;
                }
            });
            // Without room on the graphics card it isn't shown, as everything else then
            let line = Line { proxy: added.ok()?, is_seen };
            line.show(seen);
            Some(line)
        };
        parts.into_iter().flatten().filter_map(line).collect()
    }

    /// Lights the parts as this says, and those that aren't in it like the view
    pub fn light(&mut self, mut lights: HashMap<u32, PartLight>) {
        for (id, thing) in &mut self.things {
            let light = lights.remove(id).unwrap_or_default();
            if thing.light != light {
                thing.meshes.iter().for_each(|piece| piece.light(&light));
                thing.light = light;
            }
        }
    }

    /// Changes what the objects show beside themselves. Returns what has to be worked out for that.
    pub fn dress(&mut self, wanted: &Wanted) -> Vec<Asked> {
        self.things.iter_mut().flat_map(|(id, thing)| thing.dress.ask(*id, wanted)).collect()
    }

    /// Shows what was worked out, if it still is wanted. Returns the models of grass, which have to be loaded.
    pub fn put_dress(
        &mut self,
        made: Vec<Made>,
        settings: &Settings,
        resources: &Resources,
    ) -> Vec<ResourceDescriptor> {
        let maker = Maker { card: &self.card, scene: &self.scene, markers: &self.markers, settings, resources };
        let mut models = Vec::new();
        for made in made {
            if let Some(thing) = self.things.get_mut(&made.object) {
                thing.dress.put(made, &maker, &mut models);
                thing.dress.show(&thing.seen);
            }
        }
        models
    }

    /// Gives a character its meshes, if it still is the same
    pub fn put_character(&mut self, of: &Composite, proxy: MeshProxy) {
        let Some(thing) = self.things.get_mut(&of.object) else { return };
        if matches!(&thing.drawn.shape, Shape::Composite { appearance, .. } if *appearance == of.appearance) {
            let piece = Piece { proxy, place: Matrix4x4::IDENTITY };
            piece.show(&thing.seen);
            piece.light(&thing.light);
            thing.meshes = vec![piece];
        }
    }

    /// Shows a marker for each model that has nothing to show now that it was loaded, and takes it away when it has. `loaded` says
    /// of which objects the files were loaded; the others are those whose models came or went by themselves.
    pub fn mark_empty(&mut self, loaded: impl IntoIterator<Item = u32>, settings: &Settings) {
        let mut objects = std::mem::take(&mut *self.arrived.objects.lock());
        objects.extend(loaded);
        for id in objects {
            let Some(thing) = self.things.get(&id) else { continue };
            let (Shape::Model { instead, .. } | Shape::Composite { instead, .. }) = &thing.drawn.shape else {
                continue;
            };
            let is_empty = !thing.meshes.first().is_some_and(|piece| piece.proxy.has_triangles());
            if is_empty == thing.instead.is_empty() {
                let lines = match is_empty {
                    true => self.lines(id, *instead, thing.drawn.filter, &thing.seen, settings),
                    false => Vec::new(),
                };
                if let Some(thing) = self.things.get_mut(&id) {
                    thing.instead = lines;
                }
            }
        }
    }

    pub fn clear(&mut self) {
        self.things.clear();
    }

    /// What a box may select: the kind of an object, unless it can't be seen
    pub fn kind(&self, object: u32) -> Option<ObjectKind> {
        self.things.get(&object).filter(|thing| thing.seen.is_visible).map(|thing| thing.drawn.kind)
    }

    /// Around these objects. Without what isn't drawn.
    pub fn bounds(&self, objects: impl IntoIterator<Item = u32>) -> Option<BoundingBox> {
        let of = |object| self.things.get(&object)?.bounds();
        objects.into_iter().filter_map(of).reduce(BoundingBox::combine)
    }

    /// The same, but only for what the user hasn't hidden
    pub fn seen_bounds(&self, objects: &[u32]) -> Option<BoundingBox> {
        let is_seen = |object: &u32| self.things.get(object).is_some_and(|thing| thing.seen.is_visible);
        self.bounds(objects.iter().copied().filter(is_seen))
    }

    /// What a camera that looks for these should show. A marker is shown with some room around it.
    pub fn framing(&self, objects: &[u32]) -> Option<BoundingBox> {
        let of = |object: &u32| {
            let thing = self.things.get(object)?;
            match thing.meshes.is_empty() {
                true => Some(thing.lines.first()?.proxy.framing().transform(&thing.seen.world)),
                false => thing.bounds(),
            }
        };
        objects.iter().filter_map(of).reduce(BoundingBox::combine)
    }

    /// The middle of what is drawn for an object
    pub fn middle(&self, object: u32) -> Option<Vector3> {
        Some(self.bounds([object])?.center())
    }

    /// How many meshes and markers an object has, and whether it is seen
    #[cfg(test)]
    pub fn look_at(&self, object: u32) -> Option<(usize, usize, bool)> {
        let thing = self.things.get(&object)?;
        Some((thing.meshes.len(), thing.lines.len() + thing.instead.len(), thing.seen.is_visible))
    }

    #[cfg(test)]
    pub fn dress_of(&self, object: u32) -> Option<&Worn> {
        Some(&self.things.get(&object)?.dress)
    }

    /// What its model is drawn with
    #[cfg(test)]
    pub fn mesh_of(&self, object: u32) -> MeshLook {
        self.things[&object].meshes[0].proxy.look()
    }

    /// How many lines of an object are seen
    #[cfg(test)]
    pub fn seen_lines(&self, object: u32) -> usize {
        let thing = &self.things[&object];
        thing.lines.iter().chain(&thing.instead).filter(|line| line.proxy.look().visible).count()
    }
}

impl Arrived {
    fn tell(&self, object: u32) {
        self.objects.lock().insert(object);
        self.viewport.changed();
    }
}
