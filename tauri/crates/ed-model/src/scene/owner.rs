//! Keeps the scene as the project is, and lets the user select and move there. It runs on the viewport's thread.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use ed_map::scene::EnvironmentLight;
use sb_assets::flver::flver2::Flver2;
use sb_assets::flver::{Dummy, Node};
use sb_contract::list::SelectMode;
use sb_contract::ProjectId;
use sb_io::{Matrix4x4, Vector3};
use sb_render::presenter::Change;
use sb_render::resources::Session;
use sb_render::scene_core::SelectableId;
use sb_render::viewport_host::{Stage, Surroundings, ViewportOwner};
use sb_settings::{GizmosMode, GizmosSpace, RenderFilter, Settings, ViewportSettings};
use sb_viewport::{selection_place, Drag, GizmoChoice, GizmoTarget, Transform, ViewportCamera};

use super::picture::{Now, Picture};
use super::resources::{is_drawn, load_textures, ModelResources, Pending, Written};
use super::shown::{viewport_kind, Moved};
use super::Open;
use crate::model_core::pose::{
    bone_world_matrices, mesh_gizmo_pose, mesh_movement, DummyChange, NodeChange, Placed, Pose,
};
use crate::model_core::{ModelViews, ObjectKind};
use crate::model_edits::edit_model;
use crate::model_edits::mesh_transform::drawn_center;
use crate::model_edits::transform;
use std::sync::atomic::Ordering::Relaxed;

/// A model is much smaller than a map, so the camera goes slower. C#: `MoveSpeedFactor`.
const CAMERA_SPEED: f32 = 0.25;

pub(super) struct Owner {
    stage: Stage,
    project: ProjectId,
    open: Arc<Open>,
    resources: Arc<ModelResources>,
    picture: Option<Picture>,
    is_loading: bool,
    /// Counts the changes of the model
    stamp: u64,
    /// The model isn't drawn as it is now
    is_outdated: bool,
    writing: Option<Writing>,
    /// The moves of meshes that the drawn ones don't have yet
    moves: Vec<MeshMove>,
    /// The bones and dummies while they are dragged
    rig: Option<Flver2>,
    /// Of what the handles move: where it is, and the middle of what is drawn for it. Until something changes.
    places: Option<Vec<(Transform, Option<Vector3>)>>,
    /// The camera is to go to the model once it is there
    is_fit_wanted: bool,
    filters: [Option<bool>; 4],
    /// There is no map here, so that of one is borrowed, in games with light volumes
    light: Option<EnvironmentLight>,
}

/// A model on its way into memory
struct Writing {
    stamp: u64,
    flver: Arc<Flver2>,
    ids: Vec<u32>,
    outcome: Pending<Outcome>,
}

enum Outcome {
    Written(Written),
    /// Nothing that is drawn has changed
    Same,
    Failed,
}

struct MeshMove {
    stamp: u64,
    meshes: Vec<u32>,
    movement: Matrix4x4,
}

/// What a [`Writing`] is for
struct Order {
    flver: Arc<Flver2>,
    before: Option<Arc<Flver2>>,
    /// While a model is loaded, not when it is edited
    session: Option<Session>,
    outcome: Pending<Outcome>,
}

impl Owner {
    pub fn new(stage: &Stage, project: ProjectId, open: Arc<Open>, resources: &Arc<ModelResources>) -> Self {
        let is_lit = stage.viewport.options().lights.map;
        let light = is_lit.then(|| EnvironmentLight::new(stage, project, &resources.resources));
        Self {
            light: light.transpose().unwrap_or_else(|error| {
                tracing::error!("{error}");
                None
            }),
            stage: stage.clone(),
            project,
            open,
            resources: resources.clone(),
            picture: None,
            is_loading: false,
            stamp: 0,
            is_outdated: false,
            writing: None,
            moves: Vec::new(),
            rig: None,
            places: None,
            is_fit_wanted: false,
            filters: [None; 4],
        }
    }

    #[cfg(test)]
    pub fn is_settled(&self) -> bool {
        !self.is_loading && !self.is_outdated && self.writing.is_none()
    }

    #[cfg(test)]
    pub fn has_moves(&self) -> bool {
        !self.moves.is_empty()
    }

    /// `is_own` after a drag here, whose moves are shown without a new model
    fn read(&mut self, is_own: bool) {
        self.places = None;
        let now = self.stage.host.read_project(self.project, |project| Now::read(project, self.open.view));
        let new = match now {
            Ok(Now::Model(picture)) => *picture,
            Ok(Now::Loading { keeps_model: true }) => return self.is_loading = true,
            now => {
                self.is_loading = matches!(now, Ok(Now::Loading { .. }));
                (self.picture, self.writing, self.rig, self.is_outdated) = (None, None, None, false);
                self.moves.clear();
                return self.open.shown.lock().clear();
            }
        };
        self.is_loading = false;
        let settings = self.stage.host.shared.get::<Settings>();
        let before = self.picture.as_ref().filter(|before| before.model == new.model);
        if before.is_none() {
            (self.writing, self.rig, self.is_fit_wanted) = (None, None, true);
            self.moves.clear();
            self.stamp += 1;
            self.is_outdated = is_drawn(&settings, &new.name, new.game) && !new.meshes.is_empty();
        } else if before.is_some_and(|before| !Arc::ptr_eq(&before.flver, &new.flver)) {
            self.stamp += 1;
            let shown = self.open.shown.lock();
            let has_new = shown.meshes.as_ref().is_some_and(|shown| new.meshes.iter().any(|mesh| !shown.has(*mesh)));
            // An undo takes back what is only shown by a move
            let is_needed = has_new || !self.moves.is_empty() && !is_own;
            self.is_outdated |= (settings.model_editor.ModelEditor_Viewport_Live_Preview || is_needed)
                && (shown.meshes.is_some() || self.writing.is_some() || is_drawn(&settings, &new.name, new.game));
        }
        self.picture = Some(new);
        self.show(&settings);
    }

    fn show(&mut self, settings: &Settings) {
        let Some(picture) = &self.picture else { return };
        let mut offsets = HashMap::new();
        for moved in &self.moves {
            for mesh in &moved.meshes {
                let offset = offsets.entry(*mesh).or_insert(Matrix4x4::IDENTITY);
                *offset = *offset * moved.movement;
            }
        }
        let moved = Moved { rig: self.rig.as_ref(), meshes: Some(&offsets) };
        self.open.shown.lock().update(picture, &moved, settings, self.resources.resources.default_pool());
    }

    fn take_written(&mut self, settings: &Settings) {
        let outcome = self.writing.as_ref().and_then(|writing| writing.outcome.lock().take());
        let Some((outcome, writing)) = outcome.and_then(|outcome| Some((outcome, self.writing.take()?))) else {
            return;
        };
        let mut shown = self.open.shown.lock();
        match outcome {
            Outcome::Written(written) => shown.set_meshes(written, writing.flver, writing.ids),
            Outcome::Same => {
                if let Some(meshes) = &mut shown.meshes {
                    meshes.flver = writing.flver;
                }
            }
            // The last one stays, with what was moved since then
            Outcome::Failed => return,
        }
        drop(shown);
        self.moves.retain(|moved| moved.stamp > writing.stamp);
        self.places = None;
        self.show(settings);
    }

    /// Writes the model as it is now, one after the other
    fn write(&mut self, settings: &Settings) {
        if !self.is_outdated || self.writing.is_some() {
            return;
        }
        let Some(picture) = &self.picture else { return };
        self.is_outdated = false;
        let shown = self.open.shown.lock();
        // The same meshes in the same order
        let before = shown.meshes.as_ref().filter(|shown| shown.ids == picture.meshes).map(|shown| shown.flver.clone());
        let is_first = shown.meshes.is_none();
        drop(shown);

        let outcome = Pending::default();
        let (flver, ids) = (picture.flver.clone(), picture.meshes.clone());
        self.writing = Some(Writing { stamp: self.stamp, flver: flver.clone(), ids, outcome: outcome.clone() });
        let resources = &self.resources.resources;
        let session = is_first.then(|| resources.session(&picture.name));
        let order = Order { flver, before, session, outcome };
        let (origin, container, name) = (picture.origin.clone(), picture.container.clone(), picture.name.clone());
        let (all, viewport) = (self.resources.clone(), self.stage.viewport.clone());
        let work = move || {
            let is_same = order.before.is_some_and(|before| looks_the_same(&before, &order.flver));
            let finish = move |outcome| {
                *order.outcome.lock() = Some(outcome);
                viewport.changed();
            };
            if is_same {
                return finish(Outcome::Same);
            }
            let (session, resources, title) = (order.session, all.clone(), name.clone());
            let then = move |written| match written {
                Ok(written) => {
                    finish(Outcome::Written(written));
                    // An edit can have named others
                    resources.resources.load_missing_textures().when_finished(move || drop(session));
                }
                Err(error) => {
                    tracing::error!("{} {error}", resources.texts.format("MODEL_Preview_Write_Failed", &[&title]));
                    finish(Outcome::Failed);
                }
            };
            let pool = all.resources.default_pool();
            Written::start(pool, &order.flver, origin.as_deref(), is_first, (&container, &name), then);
        };
        if !is_first {
            return on_a_thread(work);
        }
        resources.unload_unused();
        resources.reserve("Models");
        // In this order the model comes with its textures
        load_textures(resources, settings, picture).when_finished(move || on_a_thread(work));
    }

    fn filter(&mut self, settings: &Settings) {
        let editor = &settings.model_editor;
        let wanted = [
            (RenderFilter::Meshes, self.open.shows_meshes.load(Relaxed)),
            (RenderFilter::Collision, self.open.shows_collision.load(Relaxed)),
            (RenderFilter::Dummies, editor.ModelEditor_DisplayDummies),
            (RenderFilter::Nodes, editor.ModelEditor_DisplayNodes),
        ];
        for ((kinds, is_shown), before) in wanted.into_iter().zip(&mut self.filters) {
            if before.replace(is_shown) != Some(is_shown) {
                self.stage.changes.send(move |scene, _| scene.show(kinds, is_shown));
            }
        }
    }

    fn fit(&mut self, camera: &mut ViewportCamera, settings: &ViewportSettings) -> bool {
        let is_coming = self.is_outdated || self.writing.is_some();
        if !self.is_fit_wanted || is_coming || self.picture.is_none() || camera.rect.width <= 0 {
            return false;
        }
        self.is_fit_wanted = false;
        let bounds = self.open.shown.lock().bounds();
        bounds.inspect(|bounds| camera.fit_box(*bounds, settings)).is_some()
    }

    fn places(&mut self) -> &[(Transform, Option<Vector3>)] {
        let Some(picture) = self.picture.as_ref().filter(|picture| !picture.movable.is_empty()) else { return &[] };
        self.places.get_or_insert_with(|| {
            let bones = bone_world_matrices(&picture.flver.nodes);
            let shown = self.open.shown.lock();
            let place = |id: &u32| Some((transform_of(picture.pose(*id, &bones)?), shown.middle(*id)));
            picture.movable.iter().filter_map(place).collect()
        })
    }

    fn preview(&mut self, from: &Pose, to: &Pose, with_scale: bool) {
        let Some(picture) = &self.picture else { return };
        self.rig = picture.dragged_rig(from, to, with_scale);
        let moved = picture.mesh_move(from, to, u64::MAX);
        let count = self.moves.len();
        self.moves.extend(moved);
        self.show(&self.stage.host.shared.get::<Settings>().clone());
        self.moves.truncate(count);
    }

    fn move_selection(&mut self, from: &Pose, to: &Pose, with_scale: bool) {
        self.rig = None;
        let Some(picture) = &self.picture else { return };
        let objects = picture.movable.clone();
        let edited = self.stage.host.edit_project(self.project, |project| {
            edit_model(project, self.open.view, |project, model, _| {
                transform(project, model, &objects, from, to, with_scale)
            })
        });
        let moved = match edited {
            Ok(edited) => edited.and_then(|_| picture.mesh_move(from, to, 0)),
            Err(error) => {
                tracing::error!("{error}");
                None
            }
        };
        self.read(true);
        // Also when nothing came of it, to show it where it was
        self.moves.extend(moved.map(|moved| MeshMove { stamp: self.stamp, ..moved }));
        self.show(&self.stage.host.shared.get::<Settings>().clone());
    }
}

impl Picture {
    /// Where the handles are for an object. `bones` are the places of all nodes.
    fn pose(&self, object: u32, bones: &[Matrix4x4]) -> Option<Pose> {
        let index = self.objects.get(&object)?.index;
        match self.placed(object) {
            Some(placed) => placed.gizmo_pose(&self.flver, self.display),
            None => {
                let center = drawn_center(&self.flver, bones, index, self.game).unwrap_or(Vector3::ZERO);
                Some(mesh_gizmo_pose(center, self.display))
            }
        }
    }

    fn placed(&self, object: u32) -> Option<Placed> {
        let object = self.objects.get(&object)?;
        match object.kind {
            ObjectKind::Node => Some(Placed::Node(object.index)),
            ObjectKind::Dummy => Some(Placed::Dummy(object.index)),
            _ => None,
        }
    }

    /// The bones and dummies after a drag that isn't over. `None` if only meshes are dragged.
    fn dragged_rig(&self, from: &Pose, to: &Pose, with_scale: bool) -> Option<Flver2> {
        let mut rig: Option<(Vec<Node>, Vec<Dummy>)> = None;
        for placed in self.movable.iter().filter_map(|object| self.placed(*object)) {
            let Some(pose) = placed.dragged(&self.flver, self.display, from, to) else { continue };
            let (nodes, dummies) = rig.get_or_insert_with(|| (self.flver.nodes.clone(), self.flver.dummies.clone()));
            match placed {
                Placed::Node(index) => {
                    let Some(new) = NodeChange::new(&nodes[index], &pose, with_scale) else { continue };
                    let node = &mut nodes[index];
                    node.translation = new.translation;
                    node.rotation = new.rotation.unwrap_or(node.rotation);
                    node.scale = new.scale.unwrap_or(node.scale);
                }
                Placed::Dummy(index) => {
                    let Some(new) = DummyChange::new(&dummies[index], &pose) else { continue };
                    let dummy = &mut dummies[index];
                    dummy.position = new.position;
                    (dummy.forward, dummy.upward) = new.directions.unwrap_or((dummy.forward, dummy.upward));
                }
            }
        }
        rig.map(|(nodes, dummies)| Flver2 { nodes, dummies, ..Default::default() })
    }

    fn mesh_move(&self, from: &Pose, to: &Pose, stamp: u64) -> Option<MeshMove> {
        let is_mesh = |object: &u32| self.objects.get(object).is_some_and(|object| object.kind == ObjectKind::Mesh);
        let meshes: Vec<u32> = self.movable.iter().copied().filter(is_mesh).collect();
        let movement = mesh_movement(self.display, from, to)?;
        (!meshes.is_empty()).then_some(MeshMove { stamp, meshes, movement })
    }
}

impl ViewportOwner for Owner {
    type Target = ();

    fn advance(&mut self, _: Instant, camera: &mut ViewportCamera, viewport: &ViewportSettings) -> Change {
        camera.speed_factor = CAMERA_SPEED;
        let settings = self.stage.host.shared.get::<Settings>();
        if self.open.is_stale.swap(false, Relaxed) {
            self.read(false);
        }
        if self.open.is_refresh_wanted.swap(false, Relaxed) {
            self.is_outdated = self.picture.as_ref().is_some_and(|picture| !picture.meshes.is_empty());
        }
        if let Some(light) = &mut self.light {
            light.advance();
        }
        self.take_written(&settings);
        self.write(&settings);
        self.filter(&settings);
        match self.fit(camera, viewport) {
            true => Change::Still,
            false => Change::None,
        }
    }

    fn refuses_edits(&self) -> bool {
        self.is_loading
    }

    fn target(&mut self, settings: &ViewportSettings) -> Option<GizmoTarget<()>> {
        let place = selection_place(self.places().iter().copied(), GizmoChoice::of(settings))?;
        let picture = self.picture.as_ref()?;
        let has_size = |object: &u32| picture.objects.get(object).is_some_and(|found| found.kind != ObjectKind::Dummy);
        Some(GizmoTarget { what: (), place, can_be_scaled: picture.movable.iter().any(has_size) })
    }

    fn selection(&mut self, settings: &ViewportSettings) -> Option<Transform> {
        let choice = GizmoChoice { space: GizmosSpace::Local, ..GizmoChoice::of(settings) };
        selection_place(self.places().iter().copied(), choice)
    }

    fn drag(&mut self, drag: &Drag<()>) {
        let (from, to, with_scale) = (pose_of(&drag.from), pose_of(&drag.to), drag.mode == GizmosMode::Scale);
        if drag.is_over {
            self.move_selection(&from, &to, with_scale);
        } else {
            self.preview(&from, &to, with_scale);
        }
    }

    fn object(&self, SelectableId(id): SelectableId) -> Option<(u32, sb_viewport::ObjectKind)> {
        let id = u32::try_from(id).ok()?;
        let object = self.picture.as_ref()?.objects.get(&id).filter(|object| !object.is_hidden)?;
        Some((id, viewport_kind(object.kind)))
    }

    fn surroundings(&self) -> Surroundings<'_> {
        self.light.as_ref().map(EnvironmentLight::surroundings).unwrap_or_default()
    }

    fn select(&mut self, mode: sb_viewport::SelectMode, found: &[u32]) {
        let mode = match mode {
            sb_viewport::SelectMode::Replace => SelectMode::Replace,
            sb_viewport::SelectMode::Add => SelectMode::Add,
            sb_viewport::SelectMode::Toggle => SelectMode::Toggle,
        };
        let select = |project: &mut _| ModelViews::select(project, self.open.view, found, mode);
        if let Err(error) = self.stage.host.edit_project(self.project, select) {
            tracing::error!("{error}");
        }
    }
}

fn on_a_thread(work: impl FnOnce() + Send + 'static) {
    if let Err(error) = std::thread::Builder::new().name("model preview".to_owned()).spawn(work) {
        tracing::error!("The model can't be drawn: {error}");
    }
}

/// Dummies and what only the editor knows of make no difference
fn looks_the_same(a: &Flver2, b: &Flver2) -> bool {
    a.header == b.header
        && a.materials == b.materials
        && a.gx_lists == b.gx_lists
        && a.nodes == b.nodes
        && a.buffer_layouts == b.buffer_layouts
        && a.meshes == b.meshes
}

fn transform_of(pose: Pose) -> Transform {
    Transform::new(pose.position, pose.rotation, pose.scale)
}

fn pose_of(transform: &Transform) -> Pose {
    Pose { position: transform.position, rotation: transform.rotation, scale: transform.scale }
}
