//! What an editor gives to its viewport

use std::sync::Arc;
use std::time::Instant;

use sb_contract::ProjectType;
use sb_io::{Vector2, Vector3};
use sb_settings::ViewportSettings;
use sb_viewport::{CameraView, Drag, GizmoTarget, Input, ObjectKind, Ray, SelectMode, Transform, ViewportCamera};

use super::Stage;
use crate::presenter::Change;
use crate::scene_core::{ChangeQueue, RenderScene, SceneResources, SelectableId};
use crate::scene_pipeline::{
    CubeTextures, FrameInput, LightTables, MapLighting, NavVolumeSlice, PickFrom, SceneLight, ScenePipeline,
};

/// The editor that a viewport belongs to: what is selected, what the handles move, which tools take the mouse, and what
/// lights the scene. C#: the `IUniverse` of a `VulkanViewport`, whose type it asks for everywhere.
///
/// Everything is called on the viewport's thread, in the order of a frame that the [module](super) describes. It may lock
/// the project, but only for a moment: the picture waits. Don't close the viewport from here or with the project locked,
/// except with [`close`](super::close), which doesn't wait.
pub trait ViewportOwner: Send + 'static {
    /// What the handles can move, besides the grids
    type Target: Copy + Send;

    /// Adds what is drawn around the scene. The light clusters are there already.
    fn add_passes(&mut self, _stage: &Stage, _pipeline: &mut ScenePipeline) {}

    /// Editor-only readbacks which must not publish the camera or selection of an offscreen capture.
    fn add_live_passes(&mut self, _stage: &Stage, _pipeline: &mut ScenePipeline) {}

    /// The settings copy belongs to an offscreen frame. Owners can supply a
    /// capture-only render mode without editing the user's shared settings.
    fn capture_settings(&self, _settings: &mut ViewportSettings) {}

    /// Moves on what moves by itself, such as an animation that plays, and the camera when something else moves it. Asked
    /// before each picture; for the next one after a pause call [`ViewportHandle::changed`](super::ViewportHandle::changed).
    fn advance(&mut self, _now: Instant, _camera: &mut ViewportCamera, _settings: &ViewportSettings) -> Change {
        Change::None
    }

    /// Apply a pending pose or lighting change even without a connected canvas.
    /// Each readiness check receives a fresh copy of the requested or live
    /// camera with the output dimensions. Set a temporary shot here on every
    /// check. The caller's explicit camera takes precedence in the final draw.
    fn advance_capture(&mut self, now: Instant, camera: &mut ViewportCamera, settings: &ViewportSettings) -> Change {
        self.advance(now, camera, settings)
    }

    /// Edits are paused, as while maps are loading. Then no handle, tool or click begins, and the camera stands still.
    /// C#: `IsEditLocked`.
    fn refuses_edits(&self) -> bool {
        false
    }

    /// Something else places the camera, so the user's keys don't. C#: `CameraInputLocked`.
    fn holds_camera(&self) -> bool {
        false
    }

    /// Walking in first person: true if it took this frame's input, and then nothing else gets it. C#: `IViewportWalker`.
    fn walk(&mut self, _walk: &mut Walk) -> bool {
        false
    }

    /// Where the handles are: at what a tool has picked, or at the selection, with
    /// [`selection_place`](sb_viewport::selection_place). A grid that is being moved goes before both.
    fn target(&mut self, _settings: &ViewportSettings) -> Option<GizmoTarget<Self::Target>> {
        None
    }

    /// The place of the selection alone, turned as its first object: [`selection_place`](sb_viewport::selection_place) with
    /// `GizmosSpace::Local`. A grid can be put there. `None` when nothing is selected.
    fn selection(&mut self, _settings: &ViewportSettings) -> Option<Transform> {
        None
    }

    /// The user drags what [`target`](Self::target) gave. Show it there, and make it an edit when `drag.is_over`.
    fn drag(&mut self, _drag: &Drag<Self::Target>) {}

    /// Lets the tools use the mouse, each in every frame. True if one of them takes the click, which then selects nothing.
    /// C#: the `HandleViewportInput` of the tools.
    fn use_tools(&mut self, _tools: &mut ToolFrame) -> bool {
        false
    }

    /// Dragging does something else than drawing a box to select. C#: `IsWallPainting`.
    fn is_painting(&self) -> bool {
        false
    }

    /// What a renderable stands for: the id that is selected, and its kind. `None` if it can't be selected now, as when it is
    /// hidden in its list.
    fn object(&self, _selects: SelectableId) -> Option<(u32, ObjectKind)> {
        None
    }

    /// The user has clicked or drawn a box around these. None were there if it is empty, which can clear the selection.
    fn select(&mut self, _mode: SelectMode, _found: &[u32]) {}

    /// What lights the scene, asked for each picture. The eye belongs to this picture,
    /// including an offscreen capture with its own camera.
    fn surroundings(&self, _eye: Vector3, _settings: &ViewportSettings) -> Surroundings<'_> {
        Surroundings::default()
    }
}

/// What lights the scene, as in [`FrameInput`]
#[derive(Clone, Copy)]
pub struct Surroundings<'a> {
    pub lighting: Option<&'a MapLighting>,
    pub part_lighting: &'a [MapLighting],
    pub lights: &'a [SceneLight],
    pub tables: LightTables,
    pub nav_volume_slice: NavVolumeSlice,
    pub env_map: u32,
    pub cube_texture: CubeTextures<'a>,
}

impl Default for Surroundings<'_> {
    fn default() -> Self {
        Self {
            lighting: None,
            part_lighting: &[],
            lights: &[],
            tables: LightTables::default(),
            nav_volume_slice: NavVolumeSlice::default(),
            env_map: 0,
            cube_texture: &|_| None,
        }
    }
}

/// For [`ViewportOwner::walk`]
pub struct Walk<'a> {
    /// Its [`exclusive`](Input::exclusive) keys can be set while walking
    pub input: &'a mut Input,
    pub camera: &'a mut ViewportCamera,
    pub settings: &'a ViewportSettings,
    /// The canvas has the keyboard. It has lost it after Escape, for example.
    pub has_focus: bool,
}

/// For [`ViewportOwner::use_tools`]
pub struct ToolFrame<'a> {
    pub now: Instant,
    pub input: &'a Input,
    pub camera: &'a mut ViewportCamera,
    pub settings: &'a ViewportSettings,
    /// Under the pointer
    pub ray: Ray,
    /// The viewport has the pointer and the keyboard, takes edits, and neither a handle nor a box is dragged. Otherwise a tool
    /// only goes on with what it has begun.
    pub can_pick: bool,
    pub eye: Eye<'a>,
}

/// Finds what is under a place of the canvas
pub struct Eye<'a> {
    pub view: CameraView,
    pub(super) focus_distance: f32,
    pub(super) game: ProjectType,
    pub(super) is_map_editor: bool,
    pub(super) settings: &'a ViewportSettings,
    pub(super) pipeline: &'a mut ScenePipeline,
    pub(super) queue: &'a mut ChangeQueue,
    pub(super) scene: &'a mut RenderScene,
    pub(super) resources: &'a Arc<SceneResources>,
    /// The scene was changed since the last picture
    pub(super) changed: &'a mut bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    /// `None` for what can't be selected
    pub selects: Option<SelectableId>,
    /// In the world
    pub point: Option<Vector3>,
}

impl Eye<'_> {
    /// What is drawn there, in pixels from the top left. It draws the scene and waits for the graphics card, so ask only
    /// for a click.
    pub fn look(&mut self, at: Vector2, from: PickFrom) -> Option<Hit> {
        // What was sent since the last picture, such as an object that was just removed
        let ran = self.queue.run(self.scene, self.resources);
        *self.changed |= ran.changed;
        if ran.is_loading {
            return None;
        }
        let nothing = Surroundings::default();
        let input = nothing.input(self.view, self.focus_distance, self.settings, self.game, self.is_map_editor, 0.0);
        let picked = self.pipeline.pick(self.scene, &input, [at.x as i32, at.y as i32], from)?;
        Some(Hit { selects: picked.selects, point: self.view.point_at(at, picked.depth) })
    }
}

impl<'a> Surroundings<'a> {
    pub(crate) fn input(
        self,
        view: CameraView,
        focus_distance: f32,
        settings: &'a ViewportSettings,
        game: ProjectType,
        is_map_editor: bool,
        material_time: f32,
    ) -> FrameInput<'a> {
        FrameInput {
            view,
            focus_distance,
            settings,
            game,
            is_map_editor,
            lighting: self.lighting,
            part_lighting: self.part_lighting,
            lights: self.lights,
            tables: self.tables,
            material_time,
            nav_volume_slice: self.nav_volume_slice,
            env_map: self.env_map,
            cube_texture: self.cube_texture,
        }
    }
}
