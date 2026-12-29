//! ModelViewportFilters changes mesh and collision visibility for one viewport.
//! Marker visibility and the choice of collision layers remain editor preferences.
use sb_contract::Registry;
use sb_render::{editor, presenter::ViewportId};
use sb_settings::{RenderFilter, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{ObjectKind, Scene};

#[derive(Clone, Copy, Deserialize, Serialize, TS)]
pub(super) struct ViewportState {
    pub meshes: bool,
    pub collision: bool,
}

impl ViewportState {
    pub fn includes(self, kind: ObjectKind) -> bool {
        match kind {
            ObjectKind::Mesh => self.meshes,
            ObjectKind::Collision | ObjectKind::Edge => self.collision,
            _ => true,
        }
    }

    fn apply(self, scene: &Scene) {
        scene.stage.changes.send(move |render, _| {
            render.show(RenderFilter::Meshes, self.meshes);
            render.show(RenderFilter::Collision, self.collision);
        });
    }
}

pub(super) struct Filters {
    pub shown: ViewportState,
    mesh_preference: bool,
}

impl Default for Filters {
    fn default() -> Self {
        // A new RenderScene starts with all draw filters enabled.
        Self { shown: ViewportState { meshes: true, collision: true }, mesh_preference: true }
    }
}

impl Scene {
    pub fn visibility(&self, settings: &Settings) -> ViewportState {
        let mut filters = self.filters.lock();
        // Honor a saved preference at startup and when explicitly changed. A prior
        // "meshes off" must still let the user turn them back on in this viewport.
        let preference = settings.model_editor.ModelEditor_ViewMeshes;
        if filters.mesh_preference != preference {
            filters.mesh_preference = preference;
            filters.shown.meshes = preference;
            filters.shown.apply(self);
        }
        filters.shown
    }
}

#[derive(Deserialize, TS)]
struct ShowKinds {
    viewport: ViewportId,
    shown: ViewportState,
}

pub(super) fn register(r: &mut Registry) {
    r.query("model/viewport/state", |project, id: ViewportId| {
        let scene = editor::state::<Scene>(project, id)?;
        Ok(scene.visibility(&project.shared.get::<Settings>()))
    });
    r.query("model/viewport/show", |project, args: ShowKinds| {
        let scene = editor::state::<Scene>(project, args.viewport)?;
        let mut current = scene.filters.lock();
        current.mesh_preference = project.shared.get::<Settings>().model_editor.ModelEditor_ViewMeshes;
        current.shown = args.shown;
        current.shown.apply(&scene);
        drop(current);
        scene.stage.viewport.changed();
        Ok(())
    });
}
