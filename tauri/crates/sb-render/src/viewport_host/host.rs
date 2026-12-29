use std::sync::Arc;
use std::time::{Duration, Instant};

use sb_contract::event::ViewportChange;
use sb_io::{Matrix4x4, Vector2};
use sb_settings::{Keybinds, Settings};
use sb_viewport::{
    BoxSelection, BoxTargets, CameraView, ClickSelection, Clicks, Drag, FinishedBox, Gizmo, GizmoChoice, GizmoFrame,
    GizmoTarget, GridKind, Input, PickTargets, ViewportCamera, ViewportRect,
};
use wgpu::{CommandEncoder, TextureView};

use super::selection_box::SelectionBox;
use super::{
    edit_settings, CameraOrder, DrawnFrame, Eye, GridTools, InputReader, SharedClock, Stage, Step, ToolFrame,
    ViewportOwner, Walk,
};
use crate::capture::{self, CaptureRequest, Captured, Readiness};
use crate::gizmos_grids::{GizmoProxies, GridProxies};
use crate::lighting::LightClusters;
use crate::mesh_proxies::MeshOptions;
use crate::presenter::protocol::{Camera, InputEvent};
use crate::presenter::{Change, Scene};
use crate::scene_core::{ChangeQueue, RenderScene, RenderSet};
use crate::scene_pipeline::{Features, PickFrom, PipelineError, ScenePipeline};
use crate::viewport_ui::CameraState;

/// How long a frame counts that comes after a pause, in seconds
const FIRST_FRAME: f32 = 1.0 / 60.0;
/// A frame that took longer doesn't move the camera further
const LONGEST_FRAME: f32 = 0.25;
/// Meshes that were added go to the graphics card when none has followed for so long
const GEOMETRY_IDLE: Duration = Duration::from_millis(100);

/// The scene of an open viewport, with everything that works in it. C#: `VulkanViewport`.
pub struct ViewportHost<O: ViewportOwner> {
    stage: Stage,
    owner: O,
    settings: Arc<Settings>,

    queue: ChangeQueue,
    scene: RenderScene,
    /// Shown while the scene is loading, so that only the background is
    empty: RenderScene,
    is_loading: bool,
    pipeline: ScenePipeline,
    selection_box: SelectionBox,

    camera: ViewportCamera,
    captured_camera: Option<sb_contract::Result<ViewportCamera>>,
    reader: InputReader,
    input: Input,
    /// What came since the last frame
    steps: Vec<Step>,
    gizmo: Gizmo<What<O::Target>>,
    handles: GizmoProxies,
    grids: Option<[(GridKind, GridProxies); 3]>,
    boxes: BoxSelection,
    clicks: ClickSelection,

    /// When the last frame was, while something moves
    moved: Option<Instant>,
    drawn: Option<Drawn>,
    /// The scene was changed since the last picture
    changed: bool,
    /// Refine at the full presentation resolution after motion stops.
    temporal: u8,
    refining: bool,
}

/// What the handles move
#[derive(Debug, Clone, Copy)]
enum What<T> {
    Grid,
    Own(T),
}

/// What the last picture shows, besides the scene
struct Drawn {
    view: CameraView,
    settings: Arc<Settings>,
    outline: Option<(Vector2, Vector2)>,
    /// Of the tables of textures
    textures: u64,
}

impl<O: ViewportOwner> ViewportHost<O> {
    /// `queue` is that of the stage
    pub fn new(stage: &Stage, queue: ChangeQueue, mut owner: O) -> Result<Self, PipelineError> {
        let resources = &stage.card.resources;
        let settings = stage.host.shared.get::<Settings>();
        let mut pipeline = ScenePipeline::new(resources, &stage.card.layout)?;
        pipeline.add_pass(Box::new(LightClusters::new(resources)?));
        owner.add_passes(stage, &mut pipeline);
        owner.add_live_passes(stage, &mut pipeline);
        stage.viewport.observe_exposure(pipeline.probe.clone());
        let grid = |kind| Ok::<_, PipelineError>((kind, GridProxies::new(resources, &stage.scene)?));
        let [first, second, third] = GridKind::ALL;
        let grids = match stage.options.grids {
            Some(_) => Some([grid(first)?, grid(second)?, grid(third)?]),
            None => None,
        };
        Ok(Self {
            selection_box: SelectionBox::new(resources)?,
            handles: GizmoProxies::new(resources, &stage.overlay)?,
            grids,
            camera: stage.viewport.camera(),
            captured_camera: None,
            boxes: BoxSelection::new(stage.options.editor),
            stage: stage.clone(),
            owner,
            settings,
            queue,
            scene: RenderScene::new(),
            empty: RenderScene::new(),
            is_loading: false,
            pipeline,
            reader: InputReader::default(),
            input: Input::default(),
            steps: Vec::new(),
            gizmo: Gizmo::default(),
            clicks: ClickSelection::default(),
            moved: None,
            drawn: None,
            changed: false,
            temporal: 0,
            refining: false,
        })
    }

    pub fn owner(&self) -> &O {
        &self.owner
    }

    pub fn camera(&self) -> &ViewportCamera {
        &self.camera
    }

    fn is_map_editor(&self) -> bool {
        self.stage.options.editor == "map"
    }

    /// Does what commands have asked for
    fn follow_orders(&mut self) {
        for order in self.stage.viewport.take_orders() {
            let settings = self.settings.clone();
            let mut camera = CameraOrder {
                camera: &mut self.camera,
                settings: &settings.viewport,
                change: Default::default(),
                edit: None,
                selection: &mut || self.owner.selection(&settings.viewport),
            };
            order(&mut camera);
            let CameraOrder { change, edit, .. } = camera;
            if let Some(edit) = edit {
                self.edit_settings(edit);
            }
            if !change.is_empty() {
                self.edit_settings(|settings| change.apply(&mut settings.viewport));
            }
        }
    }

    fn edit_settings(&mut self, edit: impl FnOnce(&mut Settings)) {
        let host = &self.stage.host;
        let event = edit_settings(&host.shared, edit);
        self.settings = host.shared.get();
        if let Some(event) = event {
            host.emit(event);
        }
    }

    /// One frame of input. C#: `VulkanViewport.Update`.
    fn step(&mut self, step: &Step, dt: f32, now: Instant) {
        if step.releases {
            self.input.release_all();
        } else {
            let mut frame = step.frame.clone();
            frame.dt = dt;
            self.input.advance(&frame);
        }
        let settings = self.settings.clone();
        let mut walk = Walk {
            input: &mut self.input,
            camera: &mut self.camera,
            settings: &settings.viewport,
            has_focus: step.has_focus,
        };
        if self.owner.walk(&mut walk) {
            return;
        }

        let view = self.camera.view(&settings.viewport);
        let has_pointer = self.camera.rect.has_pointer(self.input.pointer);
        let can_edit = step.has_focus && has_pointer && !step.releases && !self.owner.refuses_edits();
        self.move_handles(&view, has_pointer, can_edit, now);

        let boxes_are_on = settings.viewport.Viewport_Enable_Box_Selection
            && !self.gizmo.is_dragging()
            && !self.owner.is_painting()
            && !step.releases;
        let rect = self.camera.rect;
        if let Some(found) = self.boxes.update(&self.input, &rect, boxes_are_on, now, &mut self.clicks) {
            self.select_box(found, &view);
        }

        let can_pick = can_edit && !self.gizmo.is_dragging() && !self.boxes.is_selecting();
        let ray = view.ray(self.input.pointer);
        let took_click = self.with_eye(view, |owner, camera, input, eye| {
            owner.use_tools(&mut ToolFrame { now, input, camera, settings: eye.settings, ray, can_pick, eye })
        });

        // A turn that has begun goes on until the button is let go
        let mut is_busy = false;
        if (can_pick && !self.owner.holds_camera()) || self.camera.is_turning() {
            let update = self.camera.update(&self.input, &settings.viewport);
            is_busy = update.is_busy;
            if !update.settings.is_empty() {
                self.edit_settings(|settings| update.settings.apply(&mut settings.viewport));
            }
        }
        if can_pick && !took_click {
            if let Some(clicks) = self.clicks.update(&self.input, now, &self.boxes) {
                self.click(clicks);
            }
        }
        if step.has_focus && !is_busy {
            let choice = GizmoChoice::of(&self.settings.viewport);
            let new = choice.after_keys(&self.input);
            if new != choice {
                self.edit_settings(|settings| new.write(&mut settings.viewport));
            }
        }
    }

    fn move_handles(&mut self, view: &CameraView, is_active: bool, can_start: bool, now: Instant) {
        let settings = self.settings.clone();
        let editor = self.stage.options.grids;
        let tools = self.stage.host.shared.get::<GridTools>();
        let tool = editor.map(|editor| (tools.of(editor), editor.grids(&settings)));
        let grid = tool.as_ref().and_then(|(tool, grids)| tool.moving_place(grids));
        let target = match grid {
            Some(place) => Some(GizmoTarget { what: What::Grid, place, can_be_scaled: false }),
            None => self.owner.target(&settings.viewport).map(|target| GizmoTarget {
                what: What::Own(target.what),
                place: target.place,
                can_be_scaled: target.can_be_scaled,
            }),
        };
        let frame = GizmoFrame {
            settings: &settings.viewport,
            input: &self.input,
            camera: &self.camera,
            ray: view.ray(self.input.pointer),
            is_active,
            can_start,
            snap_grid: tool.as_ref().and_then(|(tool, grids)| tool.snap_grid(grids)),
        };
        let Some(drag) = self.gizmo.update(&frame, target) else { return };
        if drag.is_over {
            self.clicks.pause(now);
        }
        match (drag.what, editor, &tool) {
            (What::Own(what), ..) => {
                let Drag { mode, from, to, is_over, .. } = drag;
                self.owner.drag(&Drag { what, mode, from, to, is_over });
            }
            (What::Grid, Some(editor), Some((tool, _))) => {
                self.edit_settings(|settings| tool.drag(editor.grids_mut(settings), &drag));
            }
            (What::Grid, ..) => {}
        }
    }

    fn select_box(&mut self, found: FinishedBox, view: &CameraView) {
        let ran = self.queue.run(&mut self.scene, &self.stage.card.resources);
        self.changed |= ran.changed;
        let set = match found.targets {
            BoxTargets::Scene => RenderSet::Scene,
            BoxTargets::Overlays => RenderSet::Overlay,
        };
        let shown = self.scene.iter(set).filter(|(_, renderable)| renderable.visible);
        let objects = shown.filter_map(|(_, renderable)| {
            let (id, kind) = self.owner.object(renderable.selects?)?;
            Some((id, renderable.bounds, kind))
        });
        let ids: Vec<u32> = found.find(view, &self.settings.viewport, objects).collect();
        self.owner.select(found.mode, &ids);
    }

    fn click(&mut self, clicks: Clicks) {
        let Some(targets) = clicks.pick else { return };
        let from = match targets {
            PickTargets::All => PickFrom::All,
            PickTargets::Overlays => PickFrom::Overlay,
        };
        // The camera may have moved in this frame
        let view = self.camera.view(&self.settings.viewport);
        let at = self.input.pointer;
        let hit = self.with_eye(view, |_, _, _, mut eye| eye.look(at, from));
        let object = hit.and_then(|hit| self.owner.object(hit.selects?));
        self.owner.select(clicks.mode, object.map(|(id, _)| id).as_slice());
    }

    fn with_eye<R>(&mut self, view: CameraView, then: impl FnOnce(&mut O, &mut ViewportCamera, &Input, Eye) -> R) -> R {
        let settings = self.settings.clone();
        let eye = Eye {
            view,
            focus_distance: self.camera.focus_distance,
            game: self.stage.options.game,
            is_map_editor: self.is_map_editor(),
            settings: &settings.viewport,
            pipeline: &mut self.pipeline,
            queue: &mut self.queue,
            scene: &mut self.scene,
            resources: &self.stage.card.resources,
            changed: &mut self.changed,
        };
        then(&mut self.owner, &mut self.camera, &self.input, eye)
    }

    /// Puts what the host itself draws into the scene, and then makes the changes that were sent to it
    fn renew_scene(&mut self) {
        let settings = &self.settings.viewport;
        self.handles.show(self.gizmo.view(), settings);
        if let Some((editor, grids)) = self.stage.options.grids.zip(self.grids.as_mut()) {
            let of_editor = editor.grids(&self.settings);
            for (kind, proxies) in grids {
                proxies.show(Some(kind.of(of_editor)), settings, self.camera.transform.position);
            }
        }
        let options = MeshOptions {
            selection_outline: settings.Viewport_Enable_Selection_Outline,
            wireframe: settings.Viewport_Wireframe_Enable,
        };
        self.stage.scene.set_options(options);
        self.stage.overlay.set_options(options);

        let resources = &self.stage.card.resources;
        resources.geometry.flush_after(GEOMETRY_IDLE);
        let ran = self.queue.run(&mut self.scene, resources);
        self.changed |= ran.changed;
        self.is_loading = ran.is_loading;
        if settings.Viewport_Wireframe_Enable {
            self.scene.request_wireframes(&resources.pipelines, &self.stage.changes);
        }
    }

    /// Whether the materials move by themselves. Which ones are in view isn't known here.
    fn is_animated(&self) -> bool {
        let settings = &self.settings.viewport;
        let features = Features::new(settings, self.stage.options.game, self.is_map_editor());
        (settings.Viewport_Enable_Material_Animation || self.pipeline.probe.adapting())
            && features.is_game
            && !self.is_loading
    }
}

impl<O: ViewportOwner> Scene for ViewportHost<O> {
    fn input(&mut self, size: [u32; 2], events: &[InputEvent]) {
        self.camera.rect = ViewportRect::new(0, 0, size[0] as i32, size[1] as i32);
        self.steps.extend(self.reader.read(events));
    }

    fn advance(&mut self) -> Change {
        let now = Instant::now();
        let shared = &self.stage.host.shared;
        self.settings = shared.get();
        self.input.keybinds = shared.get::<Keybinds>();
        self.follow_orders();
        let of_owner = self.owner.advance(now, &mut self.camera, &self.settings.viewport);

        let passed = self.moved.map_or(FIRST_FRAME, |moved| (now - moved).as_secs_f32().min(LONGEST_FRAME));
        let steps = std::mem::take(&mut self.steps);
        for step in &steps {
            self.step(step, passed / steps.len() as f32, now);
        }
        let camera_change = self.stage.viewport.update_camera(now, &mut self.camera, &self.settings.viewport);
        self.renew_scene();

        let view = self.camera.view(&self.settings.viewport);
        let outline = self.boxes.outline(&self.camera.rect);
        let resources = &self.stage.card.resources;
        let mut change = Change::None;
        if self.changed || of_owner == Change::Still || camera_change == Change::Still {
            change = Change::Still;
        }
        // Without the size: the presenter knows when that is another one
        let moves = self.drawn.as_ref().is_none_or(|drawn| {
            if !Arc::ptr_eq(&drawn.settings, &self.settings) || resources.textures.has_changes(drawn.textures) {
                change = Change::Still;
            }
            drawn.outline != outline || drawn.view != view
        });
        // While meshes wait for the graphics card nobody else says that it is time to send them
        let drags = self.gizmo.is_dragging() && change != Change::None;
        let moves =
            moves || drags || of_owner == Change::Moving || camera_change == Change::Moving || self.is_animated();
        if moves || resources.geometry.has_waiting() {
            change = Change::Moving;
        }
        self.refining = change == Change::None && self.temporal > 0 && !self.is_loading;
        if self.refining {
            change = Change::Still;
        }
        self.moved = (change == Change::Moving).then_some(now);
        let before = self.stage.viewport.show_camera(&self.camera);
        if CameraState::of(&before) != CameraState::of(&self.camera) {
            self.stage.viewport.tell(&self.stage.host, ViewportChange::Camera);
        }
        change
    }

    fn capture_ready(&mut self, picture: Option<&CaptureRequest>) -> Readiness {
        self.settings = self.stage.host.shared.get::<Settings>();
        self.follow_orders();
        // Detached captures can run with no live frame credits. Flush the
        // owner's pending pose, lighting and visibility before draining the
        // scene queue, but leave live input and gizmo gestures untouched.
        if let Some(request) = picture {
            let requested = request.camera_at(&self.camera, &self.settings.viewport);
            self.captured_camera = Some(requested.map(|mut camera| {
                // The owner may supply a cutscene pose for an unplaced shot.
                // Explicit placements still win, as they do in the live view.
                let placed = (request.camera.is_some() || request.orbit.is_some()).then(|| camera.clone());
                self.changed |=
                    self.owner.advance_capture(Instant::now(), &mut camera, &self.settings.viewport) != Change::None;
                placed.unwrap_or(camera)
            }));
        }
        self.renew_scene();
        if self.is_loading {
            Readiness::Loading
        } else if self.stage.card.resources.geometry.has_waiting()
            || self.stage.card.resources.pipelines.is_building()
            || self.stage.changes.waiting() != 0
            || self.stage.viewport.resources().is_some_and(|pool| pool.is_loading())
        {
            Readiness::Settling
        } else {
            Readiness::Ready
        }
    }

    fn snap_depth(
        &mut self,
        request: &crate::scene_pipeline::SnapDepthRequest,
    ) -> sb_contract::Result<Vec<Option<f32>>> {
        let settings = &self.settings.viewport;
        let game = self.stage.options.game;
        let is_map_editor = self.is_map_editor();
        let is_game = Features::new(settings, game, is_map_editor).is_game;
        let clock = self.stage.host.shared.get::<SharedClock>();
        let time = clock.0.lock().time(Instant::now(), settings, is_game);
        let input = self.owner.surroundings(self.camera.transform.position, settings).input(
            self.camera.view(settings),
            self.camera.focus_distance,
            settings,
            game,
            is_map_editor,
            time,
        );
        self.stage.card.resources.textures.update();
        self.pipeline.snap_depth(&self.scene, &input, request)
    }

    fn capture(&mut self, gpu: &crate::gpu_core::Gpu, request: &CaptureRequest) -> sb_contract::Result<Captured> {
        use sb_settings::RenderFilter as Filter;
        let mut camera = match self.captured_camera.take() {
            Some(camera) => camera?,
            None => request.camera_at(&self.camera, &self.settings.viewport)?,
        };
        let output = capture::output(gpu, request.size)?;
        // An override can have a completely different view of the light. A new meter goes straight to
        // the requested view's target EV. Its history, targets and temporal frames stay out of the live view.
        let resources = &self.stage.card.resources;
        let error = |e: PipelineError| sb_contract::AppError::internal(e.to_string());
        let mut pipeline = ScenePipeline::new(resources, &self.stage.card.layout).map_err(error)?;
        pipeline.capture_materials(request.material);
        pipeline.add_pass(Box::new(LightClusters::new(resources).map_err(error)?));
        self.owner.add_passes(&self.stage, &mut pipeline);
        let [width, height] = request.size;
        camera.rect = ViewportRect::new(0, 0, width as i32, height as i32);
        let mut settings = self.settings.viewport.clone();
        self.owner.capture_settings(&mut settings);
        // A single offscreen frame has no history with which to resolve a jittered sample.
        settings.Viewport_Post_Taa = false;
        let game = self.stage.options.game;
        let is_map_editor = self.is_map_editor();
        let is_game = Features::new(&settings, game, is_map_editor).is_game;
        let clock = self.stage.host.shared.get::<SharedClock>();
        let time = clock.0.lock().time(Instant::now(), &settings, is_game);
        let input = self.owner.surroundings(camera.transform.position, &settings).input(
            camera.view(&settings),
            camera.focus_distance,
            &settings,
            game,
            is_map_editor,
            time,
        );
        let old_filter = self.scene.filter;
        if request.hide_helpers {
            for kind in [
                crate::gizmos_grids::GRIDS,
                Filter::Debug,
                Filter::Editor,
                Filter::Collision,
                Filter::Navmesh,
                Filter::Region,
                Filter::Light,
                Filter::AutoInvade,
                Filter::Dummies,
                Filter::Nodes,
                Filter::LightProbe,
                Filter::ConnectCollision,
                Filter::ObjectCollision,
            ] {
                self.scene.show(kind, false);
            }
        }
        self.stage.card.resources.textures.update();
        let drawn = pipeline.draw(&self.scene, &input, &output);
        self.scene.filter = old_filter;
        // The page keeps its camera, rectangle and frame credits. Its next draw must use the live targets again.
        self.changed = true;
        self.stage.viewport.changed();
        if !drawn {
            return Err(sb_contract::AppError::internal("Not enough graphics memory for the scene"));
        }
        capture::read(gpu, &output, pipeline.target().filter(|_| request.material))
    }

    fn draw(&mut self, encoder: &mut CommandEncoder, target: &TextureView, size: [u32; 2]) -> Camera {
        let settings = &self.settings.viewport;
        let view = self.camera.view(settings);
        let outline = self.boxes.outline(&self.camera.rect);
        let ViewportRect { width, height, .. } = self.camera.rect;
        let resources = &self.stage.card.resources;
        // Before it is drawn, so that what arrives meanwhile isn't taken for shown
        let textures = resources.textures.update();
        self.changed = false;

        let game = self.stage.options.game;
        let is_map_editor = self.is_map_editor();
        let is_game = Features::new(settings, game, is_map_editor).is_game;
        let clock = self.stage.host.shared.get::<SharedClock>();
        let time = clock.0.lock().time(Instant::now(), settings, is_game);
        // The picture can be smaller than the canvas
        let drawn_view = CameraView { rect: ViewportRect::new(0, 0, size[0] as i32, size[1] as i32), ..view };
        let input = self.owner.surroundings(drawn_view.position, settings).input(
            drawn_view,
            self.camera.focus_distance,
            settings,
            game,
            is_map_editor,
            time,
        );
        let scene = if self.is_loading { &self.empty } else { &self.scene };
        // Without memory for it the picture stays as it was, which the card has reported
        if self.pipeline.draw(scene, &input, target) {
            self.temporal = if size != [width.max(1) as u32, height.max(1) as u32] {
                0
            } else if self.refining && self.drawn.as_ref().is_some_and(|last| last.view == view) {
                self.temporal.saturating_sub(1)
            } else {
                self.pipeline.temporal_samples
            };
            if self.temporal > 0 && !self.is_loading {
                self.stage.viewport.changed();
            }
        }
        let geometry = resources.geometry.footprint();
        self.stage.viewport.show_drawn(DrawnFrame {
            times: self.pipeline.times(),
            look: self.pipeline.look().clone(),
            effects: self.pipeline.effects().to_vec(),
            geometry,
            depth: self.pipeline.depth,
        });
        if let Some(corners) = outline {
            let scale = [size[0] as f32 / width.max(1) as f32, size[1] as f32 / height.max(1) as f32];
            self.selection_box.draw(resources, encoder, target, size, corners, scale);
        }
        self.drawn = Some(Drawn { view, settings: self.settings.clone(), outline, textures });
        Camera { view: columns(&view.drawn_view), projection: columns(&view.projection) }
    }
}

/// Of the matrix that WGSL has, which multiplies from the other side
fn columns(matrix: &Matrix4x4) -> [f32; 16] {
    let mut numbers = [0.0; 16];
    for (column, row) in numbers.as_chunks_mut::<4>().0.iter_mut().zip(matrix.rows()) {
        *column = [row.x, row.y, row.z, row.w];
    }
    numbers
}
