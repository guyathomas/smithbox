//! For each object keep the proxies that own its references to geometry. Selection, masks and movements
//! only update their appearance. Only a new model, shape or edited HKX needs to replace a proxy.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Weak};

use super::lights::Lamp;
use sb_contract::{DocId, Result, TaskContext};
use sb_render::collision::hit_filter;
use sb_render::debug_primitives::{FogVolume, Marker, PrimitiveLook, PrimitiveProxy};
use sb_render::mesh_proxies::{MeshLook, MeshProxy};
use sb_render::scene_core::{RenderSet, SelectableId};
use sb_render::scene_pipeline::RenderMode;
use sb_settings::{RenderFilter, Settings};
use sb_viewport::{BoundingBox, DisplayGroups, DrawGroups};

use super::assets::{Parts, Requests, Sources};
use super::character::Character;
use super::environment::Environment;
use super::snapshot::{filters, MapObjects, Object, Snapshot};
use super::{failed, MapLabel, MapPicture, RegionFilter, Scene};

enum Body {
    Mesh(Arc<MeshProxy>),
    Marker { wire: PrimitiveProxy, fill: Option<PrimitiveProxy>, fog: Option<PrimitiveProxy> },
}

pub(super) struct DrawnObject {
    pub item: Arc<Object>,
    pub animation: Option<Arc<ed_preview::animation::Target>>,
    sources: Arc<Sources>,
    body: Body,
    extra: Option<MeshProxy>,
    shown: Option<Appearance>,
}

#[derive(PartialEq)]
struct Appearance {
    visible: bool,
    ghost: bool,
    shadows: (bool, bool),
    hidden_layers: u8,
    lighting_set: u8,
    lightmaps: Option<super::lightmaps::Binding>,
    selected: bool,
    icon: bool,
    groups: Arc<DrawGroups>,
    world: sb_io::Matrix4x4,
    color: Option<[f32; 4]>,
}

impl DrawnObject {
    #[cfg(test)]
    pub(super) fn mesh_proxy(&self) -> Arc<MeshProxy> {
        let Body::Mesh(mesh) = &self.body else { panic!("expected a mesh") };
        mesh.clone()
    }

    #[cfg(test)]
    pub(super) fn loaded_meshes(&self) -> usize {
        let Body::Mesh(mesh) = &self.body else { return 0 };
        (0..self.sources.assets.len()).filter(|&index| !mesh.parts(index).is_empty()).count()
    }

    #[cfg(test)]
    pub(super) fn marker(&self) -> Option<PrimitiveLook> {
        let Body::Marker { wire, fog, .. } = &self.body else { return None };
        Some(fog.as_ref().unwrap_or(wire).look())
    }

    #[cfg(test)]
    pub(super) fn lighting(&self) -> (u8, Option<Arc<sb_render::lighting::LightmapBinding>>) {
        if let Body::Mesh(mesh) = &self.body {
            let look = mesh.look();
            (look.lighting_set, look.lightmaps)
        } else {
            // A synthetic map can supply a lightmap before its FLVER has been loaded.
            let shown = self.shown.as_ref().expect("the part has been shown");
            (shown.lighting_set, shown.lightmaps.as_ref().map(|binding| binding.0.clone()))
        }
    }

    fn new(
        scene: &Scene,
        item: Arc<Object>,
        sources: Arc<Sources>,
        parts: &Parts,
        settings: &Settings,
        character: Option<Character>,
        environment: &Environment,
    ) -> Result<Self> {
        if let Some(character) = character {
            let animation = character.target(scene);
            return Ok(Self { item, animation, sources, body: Body::Mesh(character.mesh), extra: None, shown: None });
        }
        let stage = &scene.stage;
        let select = Some(SelectableId(item.id.into()));
        let look = MeshLook { world: item.world, filter: item.filter, selects: select, ..Default::default() };
        let model = (!sources.assets.is_empty()).then(|| {
            let assets = sources.assets.iter().map(|asset| asset.source(scene, parts));
            MeshProxy::new(&stage.scene, assets, look.clone())
        });
        let extra = sources.object_collision.as_ref().map(|asset| {
            MeshProxy::new(
                &stage.scene,
                [asset.source(scene, parts)],
                MeshLook { filter: RenderFilter::ObjectCollision, ..look.clone() },
            )
        });
        let body = if let Some(proxy) = model.filter(|proxy| proxy.has_triangles()) {
            if settings.viewport.Viewport_Enable_Model_Masks && item.masks.is_some() {
                proxy.change_source(0, |look| look.filter.masks.clone_from(&item.masks));
            }
            Body::Mesh(Arc::new(proxy))
        } else {
            let game_light =
                item.kind == sb_viewport::ObjectKind::Light && RenderMode::of(&settings.viewport) == RenderMode::Game;
            let add = |marker: Marker, fill: bool| {
                let marker = match marker {
                    Marker::Light(kind) if game_light => Marker::LightPlace(kind),
                    marker => marker,
                };
                scene
                    .markers
                    .add(
                        |set| match set {
                            RenderSet::Scene => &stage.scene,
                            RenderSet::Overlay => &stage.overlay,
                        },
                        marker,
                        &settings.viewport,
                        &settings.graphics,
                        |look| {
                            look.world = item.world;
                            if !game_light && !fill {
                                look.shape = item.icon.shape;
                            }
                            look.filter = item.filter;
                            look.can_be_clicked = !fill;
                            look.selects = if fill { None } else { select };
                            look.visible = !fill;
                        },
                    )
                    .map_err(failed)
            };
            let wire = add(item.icon.marker, false)?;
            let fill = item.icon.fill.map(|marker| add(marker, true)).transpose()?;
            let fog = if let Some(source) = &item.fog {
                let pool = scene.assets.resources.default_pool();
                let texture = |name: &Option<String>| name.as_deref().filter(|s| !s.is_empty()).map(|s| pool.find(s));
                let settings = environment.volume(&item).map(|s| s.as_ref().clone()).unwrap_or_default();
                let medium =
                    FogVolume { settings, height_map: texture(&source.height), color_map: texture(&source.color) };
                let look = PrimitiveLook { world: item.world, selects: select, ..Default::default() };
                Some(PrimitiveProxy::fog_volume(&stage.scene, look, medium).map_err(failed)?)
            } else {
                None
            };
            Body::Marker { wire, fill, fog }
        };
        let animation = match &body {
            Body::Mesh(mesh) => super::animation::target(scene, &item, &sources, mesh),
            _ => None,
        };
        Ok(Self { item, sources, body, extra, shown: None, animation })
    }

    fn same(&self, item: &Object, sources: &Sources) -> bool {
        self.item.icon == item.icon
            && self.item.filter == item.filter
            && self.item.masks == item.masks
            && self.item.character == item.character
            && self.item.fog == item.fog
            && *self.sources == *sources
    }

    fn recolor(&self, settings: &Settings) {
        let viewport = &settings.viewport;
        match &self.body {
            Body::Mesh(mesh) => {
                for (index, asset) in self.sources.assets.iter().enumerate() {
                    if let Some(color) = asset.collision_color(viewport) {
                        mesh.recolor_collision(index, color);
                    }
                }
            }
            Body::Marker { wire, fill, .. } => {
                let colors = |marker: Marker| marker.look(viewport, &settings.graphics).look;
                wire.recolor(&colors(self.item.icon.marker));
                if let (Some(fill), Some(marker)) = (fill, self.item.icon.fill) {
                    fill.recolor(&colors(marker));
                }
            }
        }
        if let (Some(mesh), Some(asset)) = (&self.extra, &self.sources.object_collision) {
            if let Some(color) = asset.collision_color(viewport) {
                mesh.recolor_collision(0, color);
            }
        }
    }

    fn apply(&mut self, next: Appearance) {
        if self.shown.as_ref() == Some(&next) {
            return;
        }
        let group = next.groups.groups.is_some().then(|| next.groups.clone());
        let mesh = |proxy: &MeshProxy| {
            proxy.change(|look| {
                look.visible = next.visible;
                look.world = next.world;
                look.selected = next.selected;
                look.out_of_focus = next.ghost;
                look.groups = group.clone();
                (look.casts_shadow, look.receives_shadow) = next.shadows;
                look.collision_color = next.color;
                look.lighting_set = next.lighting_set;
                look.lightmaps = next.lightmaps.as_ref().map(|b| b.0.clone());
            })
        };
        let marker = |proxy: &PrimitiveProxy, fill: bool, active: bool| {
            proxy.change(|look| {
                look.visible = next.visible && !next.icon && active;
                look.world = next.world;
                look.selected = next.selected && !fill;
                look.out_of_focus = next.ghost;
                look.groups = group.clone();
            })
        };
        match &self.body {
            Body::Mesh(proxy) => {
                mesh(proxy);
                let previous = self.shown.as_ref().map(|s| s.hidden_layers).unwrap_or(0);
                if previous != next.hidden_layers {
                    for (index, layer) in self.sources.collision_layers.iter().enumerate() {
                        let mask = 1 << (*layer as u8);
                        if (previous ^ next.hidden_layers) & mask != 0 {
                            proxy.change_source(index, |look| look.visible = next.hidden_layers & mask == 0);
                        }
                    }
                }
            }
            Body::Marker { wire, fill, fog } => {
                marker(wire, false, fog.is_none() || next.selected);
                if let Some(volume) = fog {
                    marker(volume, false, true);
                }
                if let Some(fill) = fill {
                    marker(fill, true, next.selected || matches!(self.item.icon.marker, Marker::MapLimit));
                }
            }
        }
        if let Some(proxy) = &self.extra {
            mesh(proxy);
        }
        self.shown = Some(next);
    }

    pub fn object_model(&self, scene: &Scene, visible: bool) -> super::ObjectModel {
        let mut world = self.item.world;
        let mut source = None;
        let mut model = None;
        if let Body::Mesh(proxy) = &self.body {
            world = proxy.look().world;
            for (i, asset) in self.sources.assets.iter().enumerate() {
                if let Some((loaded, resource)) = asset.loaded_model(scene) {
                    if let Some(look) = proxy.source_look(i) {
                        world = look.attach * world;
                    }
                    source = Some(loaded);
                    model = Some(resource);
                    break;
                }
            }
        }
        super::ObjectModel {
            object: self.item.id,
            map: self.item.map,
            name: self.item.name.clone(),
            visible,
            world,
            bounds: self.bounds(),
            model_requested: self.sources.assets.iter().any(|asset| asset.is_model()),
            source,
            model,
            resources: scene.assets.resources.clone(),
        }
    }

    pub fn local_bounds(&self) -> Option<BoundingBox> {
        match &self.body {
            Body::Mesh(proxy) => proxy.local_bounds(),
            Body::Marker { .. } => None,
        }
    }

    pub fn bounds(&self) -> Option<BoundingBox> {
        match &self.body {
            Body::Mesh(proxy) => proxy.bounds(),
            Body::Marker { wire, .. } => Some(wire.framing().transform(&self.item.world)),
        }
    }
}

#[derive(Default)]
pub(super) struct Drawn {
    colors: Weak<Settings>,
    pub objects: BTreeMap<u32, DrawnObject>,
    pub selected: Vec<u32>,
    pub hidden: HashSet<u32>,
    pub hidden_layers: HashMap<u32, u8>,
    pub display: DisplayGroups,
    pub overrides: HashMap<u32, DrawGroups>,
    pub region_icons: bool,
    pub icons: Arc<[super::icons::Candidate]>,
    pub lights: Arc<[Lamp]>,
    game_light: bool,
    msb_shadows: bool,
    primary_only: bool,
    pub environment: Arc<Environment>,
    grass: super::dressing::Layers,
    prefabs: super::dressing::Layers,
    pub sekiro: super::sekiro::Visuals,
    pub active: Option<DocId>,
    maps: Vec<Arc<MapObjects>>,
    eyes: HashSet<u32>,
    mask: crate::visibility::Mask,
    filters: Option<RenderFilter>,
    hits: HashMap<i32, [f32; 4]>,
}

pub(super) struct Changes {
    wanted: BTreeMap<u32, (Arc<Object>, Arc<Sources>)>,
    requests: Requests,
    present: HashSet<u32>,
    frame: Option<DocId>,
}

impl Changes {
    fn plan(scene: &Scene, snapshot: &Snapshot, settings: &Settings, reload: bool, environment: &Environment) -> Self {
        let project = scene.assets.resources.default_pool().project();
        let drawn = scene.drawn.read();
        let mut requests = Requests::default();
        let mut wanted = BTreeMap::new();
        let mut present = HashSet::new();
        let mut frame = None;
        let empty = Arc::new(Sources::default());
        for map in &snapshot.maps {
            let previous = drawn.maps.iter().find(|old| old.id == map.id);
            if previous.is_none() && (frame.is_none() || snapshot.active == Some(map.id)) {
                frame = Some(map.id);
            }
            // A newly resolved DrawParam may ask for reflection cubes on an already open map.
            if previous.is_none()
                || reload
                || (environment.cubes.is_some() && !std::ptr::eq(&*drawn.environment, environment))
            {
                requests.map_textures(project, map, settings);
            }
            let existing = !reload && previous.is_some_and(|old| Arc::ptr_eq(old, map));
            let changed_outfit = previous.is_some_and(|old| old.params.costume != map.params.costume);
            let mut models = HashMap::new();
            for (&id, item) in &map.items {
                present.insert(id);
                // The active fog row can change on weather or time changes without editing the FVB.
                let changed_fog = item.fog.is_some() && drawn.environment.volume(item) != environment.volume(item);
                let changed_marker = item.kind == sb_viewport::ObjectKind::Light
                    && drawn.game_light != (RenderMode::of(&settings.viewport) == RenderMode::Game);
                if existing
                    && !changed_marker
                    && !changed_fog
                    && item.filter != RenderFilter::Collision
                    && item.filter != RenderFilter::ConnectCollision
                    && item.filter != RenderFilter::Navmesh
                    && item.filter != RenderFilter::NavVolume
                {
                    continue;
                }
                let sources = if let Some(name) = item.model.as_deref() {
                    models
                        .entry((item.filter.0, name))
                        .or_insert_with(|| requests.resolve(project, settings, snapshot, map, item))
                        .clone()
                } else {
                    empty.clone()
                };
                let rebuild = reload || changed_fog || changed_marker || changed_outfit && item.character.is_some();
                if !rebuild && drawn.objects.get(&id).is_some_and(|held| held.same(item, &sources)) {
                    continue;
                }
                if let Some(fog) = &item.fog {
                    requests.fog_textures(fog);
                }
                requests.add(&sources);
                wanted.insert(id, (item.clone(), sources));
            }
        }
        Self { wanted, requests, present, frame }
    }

    pub fn run(
        scene: &Scene,
        cx: &TaskContext,
        snapshot: Snapshot,
        settings: &Arc<Settings>,
        reload: bool,
        environment: Arc<Environment>,
    ) -> Result<MapPicture> {
        let changes = Self::plan(scene, &snapshot, settings, reload, &environment);

        let mut added = Vec::new();
        if !changes.wanted.is_empty() {
            scene.assets.settings(&settings.viewport);
            let mut characters = Character::load(cx, scene, &changes.wanted, settings)?;
            let loaded = changes.requests.load(cx, scene, settings, reload)?;
            for (id, (item, assets)) in changes.wanted {
                cx.check()?;
                let object =
                    DrawnObject::new(scene, item, assets, &loaded, settings, characters.remove(&id), &environment)?;
                added.push((id, object));
            }
            scene.stage.card.resources.geometry.flush();
        }
        cx.check()?;
        let hide_helpers = scene.tools.all().iter().any(|tool| tool.hide_helpers(scene.view));
        let drawn = &mut *scene.drawn.write();
        drawn.objects.retain(|id, _| changes.present.contains(id));
        drawn.objects.extend(added);
        drawn.hidden.retain(|id| changes.present.contains(id));
        drawn.hidden_layers.retain(|id, _| changes.present.contains(id));
        drawn.overrides.retain(|id, _| changes.present.contains(id));
        drawn.active = snapshot.active;
        drawn.environment = environment;
        drawn.grass = snapshot.grass;
        drawn.prefabs = snapshot.prefabs;
        drawn.sekiro = snapshot.sekiro;
        drawn.selected = snapshot.selected;
        drawn.eyes = snapshot.hidden;
        drawn.mask = snapshot.mask;
        drawn.maps = snapshot.maps;
        let mut filter = filters(&settings.map_editor);
        if hide_helpers {
            use RenderFilter as F;
            for helper in [
                F::Debug,
                F::Editor,
                F::Collision,
                F::Navmesh,
                F::NavVolume,
                F::Region,
                F::Light,
                F::Nodes,
                F::LightProbe,
                F::ConnectCollision,
                F::ObjectCollision,
                F::EdgePoint,
                F::Dummies,
                F::DummyEnemy,
                F::DummyAsset,
                F::AutoInvade,
            ] {
                filter.0 &= !helper.0;
            }
        }
        if drawn.filters != Some(filter) {
            scene.stage.changes.send(move |scene, _| scene.filter = filter);
            drawn.filters = Some(filter);
        }
        // Shared settings are immutable snapshots. Selection and camera updates can skip
        // the color lookups. A new proxy may use an asset cached with an older palette.
        let colors = Arc::downgrade(settings);
        let recolor = !drawn.colors.ptr_eq(&colors);
        drawn.colors = colors;
        let mut hits = HashMap::new();
        for map in &drawn.maps {
            for (&id, item) in &map.items {
                if let Some(number) = item.hit_filter {
                    if let Some(color) = hit_filter(&settings.viewport, scene.stage.options.game, number) {
                        hits.insert(number, color);
                    }
                }
                let held = drawn.objects.get_mut(&id).expect("each object was prepared");
                held.item = item.clone();
                if recolor || held.shown.is_none() {
                    held.recolor(settings);
                }
            }
        }
        drawn.hits = hits;
        drawn.game_light = RenderMode::of(&settings.viewport) == RenderMode::Game;
        drawn.msb_shadows = settings.viewport.Viewport_Shadows_Use_Msb_Flags;
        drawn.primary_only = settings.map_editor.MapEditor_Lights_Default_BTL_Variant_Only;
        drawn.region_icons = !hide_helpers && settings.map_editor.MapEditor_Region_Icons;
        drawn.apply_visibility();
        let target = if let [id] = drawn.selected.as_slice() {
            drawn.objects.get(id).and_then(|object| object.animation.as_ref())
        } else {
            None
        };
        scene.animation.select(target);
        if let Some(map) = changes.frame {
            if let Some(bounds) = drawn.bounds(Some(map), &[]) {
                sb_render::editor::frame(&scene.stage.viewport, bounds);
            }
        }
        let mut picture = drawn.picture();
        picture.docs = snapshot.docs;
        picture.alias = snapshot.alias;
        for layer in scene.overlays.read().values() {
            if recolor {
                layer.recolor(settings);
            }
            picture.labels.extend(layer.labels.iter().cloned());
        }
        scene.stage.viewport.changed();
        Ok(picture)
    }
}

impl Drawn {
    #[cfg(test)]
    pub(super) fn grass_instances(&self, object: u32) -> Vec<(MeshLook, bool)> {
        let Some(layer) = self.grass.get(&object) else { return vec![] };
        layer.proxies.iter().map(|(_, proxy)| (proxy.look(), proxy.has_triangles())).collect()
    }

    pub fn has_map(&self, map: DocId) -> bool {
        self.maps.iter().any(|held| held.id == map)
    }

    pub fn visible(&self, held: &DrawnObject) -> bool {
        let Some(appearance) = &held.shown else { return false };
        appearance.visible && self.in_filter(held)
    }

    pub fn tool_visible(&self, id: u32) -> bool {
        self.objects.get(&id).is_some_and(|held| {
            (!self.eyes.contains(&id) || self.mask.reveal && self.selected.contains(&id))
                && !self.mask.absent.contains(&id)
                && self.in_filter(held)
        })
    }

    fn in_filter(&self, held: &DrawnObject) -> bool {
        let Some(appearance) = &held.shown else { return false };
        let mask = self.filters.unwrap_or(RenderFilter::All);
        let filters = mask.0;
        let extra = held.extra.is_some() && filters & RenderFilter::ObjectCollision.0 != 0;
        (extra
            || filters & held.item.filter.0 != 0
            || self.grass.get(&held.item.id).is_some_and(|layer| layer.matches(mask))
            || self.prefabs.get(&held.item.id).is_some_and(|layer| layer.matches(mask)))
            && self.display.shows(&appearance.groups)
    }

    pub fn show_objects(&mut self, objects: &[u32], shown: bool) {
        for id in objects {
            if shown {
                self.eyes.remove(id);
            } else {
                self.eyes.insert(*id);
            }
        }
        self.apply_visibility();
    }

    pub fn apply_visibility(&mut self) {
        let mut lights = Vec::new();
        let mut icons = Vec::new();
        let selected: HashSet<_> = self.selected.iter().copied().collect();
        for (&id, held) in &mut self.objects {
            let item = &held.item;
            let hidden_layers = self.hidden_layers.get(&id).copied().unwrap_or_default();
            let layers = &held.sources.collision_layers;
            let ghost = self.mask.other_maps.contains(&item.map) || self.mask.ghosts.contains(&id);
            let visible = (!self.eyes.contains(&id) || self.mask.reveal && selected.contains(&id))
                && !self.mask.absent.contains(&id)
                && (hidden_layers == 0
                    || layers.is_empty()
                    || layers.iter().any(|&layer| hidden_layers & (1 << layer as u8) == 0))
                && !self.hidden.contains(&id);
            let groups = self.overrides.get(&id).cloned().map(Arc::new).unwrap_or_else(|| item.groups.clone());
            if let Some(light) = item
                .light
                .filter(|_| visible && self.display.shows(&groups))
                .and_then(|light| light.visible(self.primary_only, selected.contains(&id)))
            {
                lights.push(light);
            }
            let icon = self.region_icons && item.kind == sb_viewport::ObjectKind::Region && !selected.contains(&id);
            let show_icon = icon
                && visible
                && self.display.shows(&groups)
                && self.filters.unwrap_or(RenderFilter::All).0 & item.filter.0 != 0;
            if let Some(bounds) = show_icon.then(|| held.bounds()).flatten() {
                icons.push(super::icons::Candidate { id, center: bounds.center(), name: item.name.clone() });
            }
            let shadows = if self.msb_shadows { item.shadows } else { (true, true) };
            for layer in self.grass.get(&id).into_iter().chain(self.prefabs.get(&id)) {
                layer.apply(item.world, visible, &groups, selected.contains(&id), ghost, shadows);
            }
            self.sekiro.apply(id, item.world, visible, &groups, ghost);
            held.apply(Appearance {
                visible,
                ghost,
                shadows,
                hidden_layers,
                lighting_set: self.environment.part_sets.get(&id).copied().unwrap_or_default(),
                lightmaps: self.environment.lightmaps.as_ref().and_then(|bindings| bindings.binding(id)),
                selected: selected.contains(&id),
                icon,
                groups,
                world: item.world,
                color: item.hit_filter.and_then(|hit| self.hits.get(&hit).copied()),
            });
        }
        for point in &self.environment.points {
            let id = point.id;
            let visible = |id: u32| {
                (!self.eyes.contains(&id) || self.mask.reveal && selected.contains(&id))
                    && !self.mask.absent.contains(&id)
                    && !self.hidden.contains(&id)
            };
            if !visible(id.region) || id.part.is_some_and(|part| !visible(part)) {
                continue;
            }
            let Some(region) = self.objects.get(&id.region) else {
                continue;
            };
            let active = selected.contains(&id.region) || selected.contains(&id.event);
            lights.push(Lamp::point(point.light, region.item.world.translation(), active));
        }
        self.lights = lights.into();
        self.icons = icons.into();
    }

    pub fn bounds(&self, map: Option<DocId>, entities: &[u32]) -> Option<BoundingBox> {
        let selected: HashSet<_> = entities.iter().copied().collect();
        self.objects
            .values()
            .filter(|held| map.is_none_or(|doc| doc == held.item.map))
            .filter(|held| selected.is_empty() || selected.contains(&held.item.id))
            .filter(|held| self.visible(held))
            .filter_map(DrawnObject::bounds)
            .reduce(BoundingBox::combine)
    }

    fn picture(&self) -> MapPicture {
        let mut result = MapPicture {
            maps: self.maps.len() as u32,
            active: self.maps.iter().find(|map| Some(map.id) == self.active).map(|map| map.name.clone()),
            objects: self.objects.len() as u32,
            ..Default::default()
        };
        let mut regions = BTreeMap::new();
        for held in self.objects.values() {
            if let Some(label) = self.mask.labels.get(&held.item.id) {
                result.labels.push(MapLabel::new(held.item.world.translation(), label.clone(), false));
            }
            if let Some(name) = &held.item.region {
                let entry = regions.entry(name).or_insert((0u32, true));
                entry.0 += 1;
                entry.1 &= !self.eyes.contains(&held.item.id);
            }
            if !self.visible(held) {
                continue;
            }
            result.visible += 1;
            if matches!(held.body, Body::Mesh(_)) {
                result.meshes += 1;
            }
            if held.shown.as_ref().is_some_and(|look| look.selected) {
                if let Some(bounds) = held.bounds() {
                    result.labels.push(MapLabel::new(bounds.center(), held.item.name.clone(), true));
                }
            }
        }
        result.regions = regions
            .into_iter()
            .map(|(name, (count, shown))| RegionFilter { shown, name: name.clone(), count })
            .collect();
        result
    }
}
