//! Keeps the scene as the maps of a view are, and lets the user select and move there. It runs on the viewport's thread.

use std::collections::HashMap;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::time::Instant;

use ed_material::bank::MaterialBank;
use ed_preview::composition::Characters;
use sb_contract::list::SelectMode;
use sb_contract::{DocId, ProjectId, TaskContext};
use sb_io::{Matrix4x4, Vector3};
use sb_render::debug_primitives::{Marker, Markers, PrimitiveProxy};
use sb_render::mesh_proxies::MeshProxy;
use sb_render::presenter::Change;
use sb_render::scene_core::{RenderSet, SelectableId};
use sb_render::viewport_host::{Stage, Surroundings, ViewportOwner};
use sb_settings::{GizmosMode, GizmosSpace, MapEditorSettings, RenderFilter, Settings, ViewportSettings};
use sb_viewport::{selection_place, Drag, GizmoChoice, GizmoTarget, ObjectKind, Transform, ViewportCamera};

use super::light::{Light, LitMap};
use super::picture::{dragged, place_of, Picture};
use super::resources::MapResources;
use super::shown::{Composite, State};
use super::Open;
use crate::actions::set_transforms;
use crate::entities::Places;
use crate::session::{self, MapSession};

pub(super) struct Owner {
    stage: Stage,
    project: ProjectId,
    open: Arc<Open>,
    resources: Arc<MapResources>,
    picture: Picture,
    /// Where things are while they are dragged
    moved: Option<HashMap<u32, Matrix4x4>>,
    filters: Vec<(RenderFilter, bool)>,
    orb: Option<PrimitiveProxy>,
    pub light: Light,
}

impl Owner {
    pub fn new(stage: &Stage, project: ProjectId, open: Arc<Open>, resources: &Arc<MapResources>) -> Self {
        let light = {
            let open = open.clone();
            let again = move || {
                open.has_new_light.store(true, Relaxed);
                open.handle.changed();
            };
            let MapResources { card, texts, light, .. } = &**resources;
            Light::new(&resources.resources, card, texts.clone(), light.clone(), Arc::new(again))
        };
        Self {
            stage: stage.clone(),
            project,
            open,
            resources: resources.clone(),
            picture: Picture::default(),
            moved: None,
            filters: Vec::new(),
            orb: None,
            light,
        }
    }

    fn settings(&self) -> Arc<Settings> {
        self.stage.host.shared.get::<Settings>()
    }

    fn read(&mut self) {
        let settings = self.settings();
        let prefab = |project: &_, asset: &str| self.resources.prefab(project, &settings, asset);
        let before = &mut self.picture;
        let had: Vec<DocId> = before.maps.iter().map(|map| map.map).collect();
        let dressing = &self.resources.dressing;
        let read = |project: &_| Picture::read(project, self.open.view, before, &prefab, dressing);
        match self.stage.host.read_project(self.project, read) {
            Ok(picture) => self.picture = picture,
            // The view or the project is being closed
            Err(_) => {
                self.picture = Picture::default();
                return self.open.shown.lock().clear();
            }
        }
        let has_new_textures = self.light.set_scene(std::mem::take(&mut self.picture.light));
        self.show(&settings);
        if has_new_textures {
            // The maps can be there already
            for map in &self.picture.maps {
                self.resources.load_textures(&settings, &map.name, &[]);
            }
        }
        self.light(&settings);
        self.dress();
        if had.iter().any(|map| !self.picture.maps.iter().any(|now| now.map == *map)) {
            self.resources.resources.unload_unused();
            self.resources.dressing.clear();
        }
        self.resources.show_edits(&self.picture.maps);
    }

    fn show(&mut self, settings: &Arc<Settings>) {
        let picture = &self.picture;
        let state = State { hidden: &picture.hidden, selected: &picture.selected, moved: self.moved.as_ref() };
        let resources = &self.resources.resources;
        let (new, composites) = self.open.shown.lock().update(picture.objects(), &state, settings, resources);
        self.put_characters(&composites, settings);
        if new.is_empty() {
            return;
        }
        for map in &picture.maps {
            let objects: HashMap<u32, _> = map.objects.iter().map(|(id, drawn)| (*id, drawn)).collect();
            let new: Vec<u32> = new.iter().copied().filter(|id| objects.contains_key(id)).collect();
            if new.is_empty() {
                continue;
            }
            let drawn: Vec<_> = new.iter().map(|id| objects[id]).collect();
            let open = self.open.clone();
            let then = move || {
                open.loaded.lock().extend(new);
                open.handle.changed();
            };
            self.resources.load(settings, &map.name, &map.name, &drawn, then);
        }
    }

    /// Shows as much of the light as is there
    fn light(&mut self, settings: &Settings) {
        let maps: Vec<LitMap> = self.picture.maps.iter().map(|map| LitMap { name: &map.name, lit: &map.lit }).collect();
        let parts = self.light.update(&maps, None, settings);
        self.open.shown.lock().light(parts);
    }

    /// Has worked out what the objects should show and don't yet
    fn dress(&self) {
        let asked = self.open.shown.lock().dress(&self.picture.wanted);
        if asked.is_empty() {
            return;
        }
        let open = self.open.clone();
        let cx = TaskContext::detached(&self.stage.host, Some(self.project));
        self.resources.dressing.make(cx, asked, move |made| {
            open.dressed.lock().push(made);
            open.handle.changed();
        });
    }

    fn take_dressed(&self, settings: &Arc<Settings>) {
        let made = std::mem::take(&mut *self.open.dressed.lock());
        if made.is_empty() {
            return;
        }
        let resources = &self.resources.resources;
        let models = self.open.shown.lock().put_dress(made, settings, resources);
        if let (false, Some(map)) = (models.is_empty(), self.picture.maps.first()) {
            self.resources.load_grass(settings, &map.name, models);
        }
    }

    /// Reads the project, so nothing of the scene may be locked
    fn put_characters(&self, composites: &[Composite], settings: &Settings) {
        if composites.is_empty() || !settings.map_editor.MapEditor_ModelLoad_Characters {
            return;
        }
        let job = self.resources.texts.get("MAP_ResourceManager_Character_Models");
        let make = |characters: &Characters, has_materials: bool, composite: &Composite| {
            let open = self.open.clone();
            let object = composite.object;
            let uses_masks = settings.viewport.Viewport_Enable_Model_Masks;
            let look = composite.look.clone();
            let resources = &self.resources.resources;
            let made = characters.mesh(
                &composite.appearance,
                resources,
                &self.stage.scene,
                look,
                job,
                uses_masks,
                has_materials,
            )?;
            made.load.when_finished(move || {
                open.loaded.lock().push(object);
                open.handle.changed();
            });
            Some(made.proxy)
        };
        let made: Result<Vec<Option<MeshProxy>>, _> = self.stage.host.read_project(self.project, |project| {
            let characters = Characters::of(project)?;
            let has_materials = !project.parts.get::<MaterialBank>()?.binders().is_empty();
            Ok(composites.iter().map(|composite| make(&characters, has_materials, composite)).collect())
        });
        let Ok(made) = made else { return };
        let mut shown = self.open.shown.lock();
        for (composite, proxy) in composites.iter().zip(made) {
            if let Some(proxy) = proxy {
                shown.put_character(composite, proxy);
            }
        }
    }

    /// Something was loaded
    fn take_loaded(&mut self, settings: &Settings) {
        let loaded = std::mem::take(&mut *self.open.loaded.lock());
        let has_new = !loaded.is_empty();
        self.open.shown.lock().mark_empty(loaded, settings);
        if has_new {
            self.resources.show_edits(&self.picture.maps);
        }
    }

    fn filter(&mut self, settings: &MapEditorSettings) {
        let wanted = filters(settings);
        if self.filters != wanted {
            for (kinds, is_shown) in wanted.iter().copied().filter(|filter| !self.filters.contains(filter)) {
                self.stage.changes.send(move |scene, _| scene.show(kinds, is_shown));
            }
            self.filters = wanted;
        }
    }

    /// The orb shows where new objects are put
    fn place_orb(&mut self, camera: &ViewportCamera, settings: &Settings) {
        if !settings.map_editor.DisplayPlacementOrb {
            return self.orb = None;
        }
        let place = placement(&camera.transform, settings.map_editor.PlacementOrb_Distance);
        let world = Matrix4x4::from_quaternion(place.rotation) * Matrix4x4::from_translation(place.position);
        match &self.orb {
            Some(orb) if orb.look().world == world => {}
            Some(orb) => orb.change(|look| look.world = world),
            None => {
                let set = |set| match set {
                    RenderSet::Scene => &self.stage.scene,
                    RenderSet::Overlay => &self.stage.overlay,
                };
                let markers = Markers::new(&self.stage.card.resources);
                let orb = markers.add(set, Marker::Placement, &settings.viewport, &settings.graphics, |look| {
                    look.world = world;
                    look.can_be_clicked = false;
                });
                self.orb = orb.ok();
            }
        }
    }

    fn places(&self) -> impl Iterator<Item = (Transform, Option<Vector3>)> {
        let shown = self.open.shown.lock();
        let place = |(id, place): &(u32, Transform)| (*place, shown.middle(*id));
        self.picture.movable.iter().map(place).collect::<Vec<_>>().into_iter()
    }

    fn preview(&mut self, drag: &Drag<()>) {
        let read = |project: &_| dragged(project, &self.picture.movable, &drag.from, &drag.to);
        self.moved = self.stage.host.read_project(self.project, read).ok();
        self.show(&self.settings());
    }

    fn move_selection(&mut self, drag: &Drag<()>) {
        self.moved = None;
        let (from, to, with_scale) = (place_of(&drag.from), place_of(&drag.to), drag.mode == GizmosMode::Scale);
        let objects: Vec<u32> = self.picture.movable.iter().map(|(id, _)| *id).collect();
        let moved = self.stage.host.edit_project(self.project, |project| {
            let session = project.parts.get::<MapSession>()?;
            let place = |id: &u32| {
                let places = Places::of(project, session.map_of(*id)?);
                Ok((*id, places.project_gizmo_delta(*id, &from, &to)?))
            };
            let places = objects.iter().map(place).collect::<sb_contract::Result<Vec<_>>>()?;
            set_transforms(project, &places, with_scale)?.map(|step| step.run(project)).transpose()
        });
        if let Err(error) = moved {
            tracing::error!("{error}");
        }
        self.read();
    }
}

/// In front of the camera and turned as it is
pub(super) fn placement(camera: &Transform, distance: f32) -> Transform {
    let forward = Vector3::UNIT_Z.rotate(camera.rotation);
    Transform::new(camera.position + forward * distance, camera.rotation, Vector3::ONE)
}

/// What the settings show of a map (`BasicFilters.cs`)
pub(super) fn filters(settings: &MapEditorSettings) -> Vec<(RenderFilter, bool)> {
    vec![
        (RenderFilter::MapPiece, settings.MapEditor_BasicFilter_MapPiece),
        (RenderFilter::Object, settings.MapEditor_BasicFilter_Object),
        (RenderFilter::Character, settings.MapEditor_BasicFilter_Character),
        (RenderFilter::DummyEnemy, settings.MapEditor_BasicFilter_DummyEnemy),
        (RenderFilter::DummyAsset, settings.MapEditor_BasicFilter_DummyAsset),
        (RenderFilter::Region, settings.MapEditor_BasicFilter_Region),
        (RenderFilter::Light, settings.MapEditor_BasicFilter_Light),
        (RenderFilter::Collision, settings.MapEditor_BasicFilter_Collision),
        (RenderFilter::ConnectCollision, settings.MapEditor_BasicFilter_ConnectCollision),
        (RenderFilter::ObjectCollision, settings.MapEditor_BasicFilter_ObjectCollision),
        (RenderFilter::Grass, settings.MapEditor_BasicFilter_Grass),
        (RenderFilter::EdgePoint, settings.MapEditor_BasicFilter_EdgePoint),
        (RenderFilter::Wall, settings.MapEditor_BasicFilter_Wall),
        // The Navigation tool draws these
        (RenderFilter::Navmesh, false),
        (RenderFilter::NavVolume, settings.MapEditor_BasicFilter_NavVolume),
        (RenderFilter::SpeedTree, settings.MapEditor_BasicFilter_SpeedTree),
        (RenderFilter::AutoInvade, settings.MapEditor_BasicFilter_InvasionPoint),
        (RenderFilter::MultiPlayerWall, settings.MapEditor_BasicFilter_MultiPlayerWall),
        (RenderFilter::MapLimit, settings.MapEditor_BasicFilter_MapLimit),
        (RenderFilter::FogVolume, settings.MapEditor_BasicFilter_FogVolume),
    ]
}

impl ViewportOwner for Owner {
    type Target = ();

    fn advance(&mut self, _: Instant, camera: &mut ViewportCamera, _: &ViewportSettings) -> Change {
        if self.open.is_stale.swap(false, Relaxed) {
            self.read();
        }
        let settings = self.settings();
        self.take_loaded(&settings);
        self.take_dressed(&settings);
        if self.open.has_new_light.swap(false, Relaxed) {
            self.light(&settings);
        }
        self.filter(&settings.map_editor);
        self.place_orb(camera, &settings);
        Change::None
    }

    fn surroundings(&self) -> Surroundings<'_> {
        self.light.surroundings()
    }

    fn refuses_edits(&self) -> bool {
        self.picture.is_loading
    }

    fn target(&mut self, settings: &ViewportSettings) -> Option<GizmoTarget<()>> {
        let place = selection_place(self.places(), GizmoChoice::of(settings))?;
        Some(GizmoTarget { what: (), place, can_be_scaled: true })
    }

    fn selection(&mut self, settings: &ViewportSettings) -> Option<Transform> {
        let choice = GizmoChoice { space: GizmosSpace::Local, ..GizmoChoice::of(settings) };
        selection_place(self.places(), choice)
    }

    fn drag(&mut self, drag: &Drag<()>) {
        if drag.is_over {
            self.move_selection(drag);
        } else {
            self.preview(drag);
        }
    }

    fn object(&self, SelectableId(id): SelectableId) -> Option<(u32, ObjectKind)> {
        let id = u32::try_from(id).ok()?;
        Some((id, self.open.shown.lock().kind(id)?))
    }

    fn select(&mut self, mode: sb_viewport::SelectMode, found: &[u32]) {
        let mode = match mode {
            sb_viewport::SelectMode::Replace => SelectMode::Replace,
            sb_viewport::SelectMode::Add => SelectMode::Add,
            sb_viewport::SelectMode::Toggle => SelectMode::Toggle,
        };
        let select = |project: &mut _| session::select(project, self.open.view, found, mode);
        if let Err(error) = self.stage.host.edit_project(self.project, select) {
            tracing::error!("{error}");
        }
    }
}
