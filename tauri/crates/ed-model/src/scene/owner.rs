use sb_render::presenter::Change;
use std::sync::{atomic::Ordering, Arc};
use std::time::Instant;

use sb_contract::{list, DocId, Result};
use sb_edit::Edit;
use sb_render::scene_core::SelectableId;
use sb_render::viewport_host::ViewportOwner;
use sb_settings::{GizmosMode, GizmosSpace, ViewportSettings};
use sb_viewport::{selection_place, Drag, GizmoChoice, GizmoTarget, ObjectKind, SelectMode, Transform};

use super::Scene;
use crate::model_core::{
    history,
    pose::{mesh_movement, Pose},
    ModelBank, ModelViews,
};
use crate::model_edits;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Model(DocId),
    Edge(crate::edge::Stamp),
}

pub(super) struct Owner {
    collision: super::collision::Frame,
    edge: super::edge::Frame,
    environment: ed_map::scene::rendering::Frame,
    scene: Arc<Scene>,
    /// Keep the objects that were selected when this drag began.
    dragging: Option<(DocId, Vec<u32>)>,
    last: Option<Instant>,
    pose: u32,
}

impl Owner {
    pub fn new(scene: Arc<Scene>) -> Self {
        Self {
            scene,
            collision: Default::default(),
            edge: Default::default(),
            environment: Default::default(),
            dragging: None,
            last: None,
            pose: 0,
        }
    }

    fn place(&self, choice: GizmoChoice) -> Option<(DocId, Transform)> {
        let drawn = self.scene.drawn.read();
        let places = drawn.places.iter().map(|(id, place)| {
            let middle = drawn.objects.get(id).and_then(|object| object.bounds()).map(|bounds| bounds.center());
            (*place, middle)
        });
        Some((drawn.doc?, selection_place(places, choice)?))
    }

    fn apply(&mut self, drag: &Drag<Target>) -> Result<()> {
        let scene = &self.scene;
        let id = match drag.what {
            Target::Model(id) => id,
            Target::Edge(stamp) => return self.edge.gizmo_drag(scene, stamp, drag.to.position, drag.is_over),
        };
        let (doc, objects) =
            self.dragging.get_or_insert_with(|| (id, scene.drawn.read().places.iter().map(|(id, _)| *id).collect()));
        let pose = |transform: Transform| Pose {
            position: transform.position,
            rotation: transform.rotation,
            scale: transform.scale,
        };
        let (from, to) = (pose(drag.from), pose(drag.to));
        let scale = drag.mode == GizmosMode::Scale;
        if !drag.is_over {
            return scene.stage.host.read_project(scene.project, |project| {
                let view = project.parts.get::<ModelViews>()?.get(scene.view)?;
                if view.model() == Some(*doc) && view.loading().is_none() {
                    let model = project.parts.get::<ModelBank>()?.open(*doc)?;
                    scene.drawn.write().preview_drag(model, objects, &from, &to, scale, view.display_rotation());
                }
                Ok(())
            });
        }
        let result = scene.stage.host.edit_project(scene.project, |project| {
            let view = project.parts.get::<ModelViews>()?.get(scene.view)?;
            if view.model() != Some(*doc) || view.loading().is_some() {
                return Ok(());
            }
            let display = view.display_rotation();
            project.take_back()?;
            let edit = model_edits::transform_in(project, *doc, objects, &from, &to, scale, display)
                .and_then(|action| action.map(|a| project.execute(history(scene.view), a)).transpose());
            let movement = match &edit {
                Ok(Some(_)) => mesh_movement(display, &from, &to),
                _ => None,
            };
            // Also restore the old placement if the move was cancelled or refused.
            if let Some(snapshot) = super::Snapshot::of(project, scene.view)? {
                scene.drawn.write().finish_drag(&snapshot, objects, movement);
            }
            edit.map(|_| ())
        });
        self.dragging = None;
        result
    }
}

impl ViewportOwner for Owner {
    type Target = Target;
    fn surroundings(
        &self,
        _eye: sb_io::Vector3,
        _settings: &ViewportSettings,
    ) -> sb_render::viewport_host::Surroundings<'_> {
        self.environment.surroundings()
    }

    fn advance(
        &mut self,
        now: Instant,
        camera: &mut sb_viewport::ViewportCamera,
        _settings: &ViewportSettings,
    ) -> Change {
        // ModelViewportView uses one quarter of the map camera's movement speed.
        camera.speed_factor = 0.25;
        let scene = &self.scene;
        let mut change = scene.animation.advance(now);
        if self.environment.refresh(&scene.preview) && change == Change::None {
            change = Change::Still;
        }
        let pose = scene.animation.revision();
        if pose != self.pose {
            scene.drawn.write().pose(&scene.animation);
            self.pose = pose;
            if change == Change::None {
                change = Change::Still;
            }
        }
        if self.dragging.is_some() || self.collision.busy() || self.edge.busy() || !scene.spin.load(Ordering::Acquire) {
            self.last = None;
            return change;
        }
        let seconds =
            self.last.replace(now).map(|last| now.saturating_duration_since(last).as_secs_f32()).unwrap_or_default();
        let Ok((doc, table)) = scene
            .stage
            .host
            .edit_project(scene.project, |project| super::turntable::attach(project, scene.view, seconds))
        else {
            return change;
        };
        if doc.is_none() || !table.running() {
            self.last = None;
            return change;
        }
        let mut drawn = scene.drawn.write();
        if drawn.doc == doc {
            drawn.turn(table.rotation());
        }
        Change::Moving
    }

    fn use_tools(&mut self, tools: &mut sb_render::viewport_host::ToolFrame) -> bool {
        self.edge.input(&self.scene, tools) || self.collision.input(&self.scene, tools)
    }
    fn is_painting(&self) -> bool {
        super::edge::Frame::active(&self.scene) || super::collision::Frame::painting(&self.scene)
    }

    fn target(&mut self, settings: &ViewportSettings) -> Option<GizmoTarget<Target>> {
        if super::edge::Frame::active(&self.scene) {
            let (stamp, place) = self.edge.gizmo_target(&self.scene, settings)?;
            return Some(GizmoTarget { what: Target::Edge(stamp), place, can_be_scaled: false });
        }
        if self.is_painting() {
            return None;
        }
        let (what, place) = self.place(GizmoChoice::of(settings))?;
        let drawn = self.scene.drawn.read();
        let can_be_scaled = drawn.places.iter().any(|(id, _)| {
            drawn.objects.get(id).is_some_and(|object| object.kind != crate::model_core::ObjectKind::Dummy)
        });
        Some(GizmoTarget { what: Target::Model(what), place, can_be_scaled })
    }

    fn selection(&mut self, settings: &ViewportSettings) -> Option<Transform> {
        self.place(GizmoChoice { space: GizmosSpace::Local, ..GizmoChoice::of(settings) }).map(|(_, place)| place)
    }

    fn drag(&mut self, drag: &Drag<Target>) {
        if let Err(error) = self.apply(drag) {
            tracing::warn!("Couldn't move objects of the model: {error}");
        }
    }

    fn object(&self, selectable: SelectableId) -> Option<(u32, ObjectKind)> {
        let id = u32::try_from(selectable.0).ok()?;
        let drawn = self.scene.drawn.read();
        let object = drawn.objects.get(&id)?;
        if !self.scene.filters.lock().shown.includes(object.kind) {
            return None;
        }
        let kind = match object.kind {
            crate::model_core::ObjectKind::Mesh => ObjectKind::Mesh,
            crate::model_core::ObjectKind::Collision => ObjectKind::Collision,
            _ => ObjectKind::Other,
        };
        object.visible.then_some((id, kind))
    }

    fn select(&mut self, mode: SelectMode, found: &[u32]) {
        let mode = match mode {
            SelectMode::Replace => list::SelectMode::Replace,
            SelectMode::Add => list::SelectMode::Add,
            SelectMode::Toggle => list::SelectMode::Toggle,
        };
        let scene = &self.scene;
        let doc = scene.drawn.read().doc;
        let result = scene.stage.host.edit_project(scene.project, |project| {
            let view = project.parts.get::<ModelViews>()?.get(scene.view)?;
            if view.model() != doc || view.loading().is_some() {
                return Ok(());
            }
            ModelViews::select(project, scene.view, found, mode)
        });
        if let Err(error) = result {
            tracing::warn!("Couldn't select objects of the model: {error}");
        }
    }
}
