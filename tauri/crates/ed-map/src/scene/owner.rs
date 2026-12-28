//! Map picks and transform handles on the drawing thread.
use std::sync::Arc;
use std::time::Instant;

use super::lights::{self, Lamp};
use sb_contract::{list, Result};
use sb_edit::Edit;
use sb_render::lighting::MapLightTable;
use sb_render::presenter::Change;
use sb_render::scene_core::SelectableId;
use sb_render::scene_pipeline::{Features, LightTables, PickFrom, SceneLight};
use sb_render::viewport_host::{Surroundings, ToolFrame, ViewportOwner, Walk};
use sb_settings::{GizmosMode, GizmosSpace, MousebindId, ViewportSettings};
use sb_viewport::{selection_place, Drag, GizmoChoice, GizmoTarget, ObjectKind, SelectMode, Transform, ViewportCamera};

use super::{Cursor, Handles, Scene, ToolTarget};
use crate::actions::set_transforms;
use crate::entities::{Places, Transform as Local};
use crate::session::{self, MapSession};

pub(super) struct Owner {
    scene: Arc<Scene>,
    dragging: Option<Vec<u32>>,
    pressed_icon: Option<u32>,
    lights: Arc<[Lamp]>,
    effects: Vec<SceneLight>,
    table: Option<MapLightTable>,
    environment: Arc<super::environment::Environment>,
}

impl Owner {
    pub fn new(scene: Arc<Scene>) -> Self {
        let table = MapLightTable::new(&scene.stage.card.resources)
            .map_err(|_| tracing::warn!("No GPU memory for map lights"))
            .ok();
        Self {
            scene,
            table,
            dragging: None,
            pressed_icon: None,
            lights: Arc::default(),
            effects: Vec::new(),
            environment: Arc::default(),
        }
    }

    fn place(&self, choice: GizmoChoice) -> Option<GizmoTarget<Option<ToolTarget>>> {
        for tool in self.scene.tools.all() {
            match tool.handles(self.scene.view, choice) {
                Handles::Objects => continue,
                Handles::Hidden => return None,
                Handles::Tool(target) => {
                    return Some(GizmoTarget {
                        what: Some(target.what),
                        place: target.place,
                        can_be_scaled: target.can_be_scaled,
                    })
                }
            }
        }
        let drawn = self.scene.drawn.read();
        let mut found =
            drawn.selected.iter().filter_map(|id| drawn.objects.get(id)).filter(|held| drawn.visible(held)).peekable();
        let first = found.peek()?;
        let can_be_scaled = matches!(first.item.kind, ObjectKind::Asset | ObjectKind::MapPiece | ObjectKind::Enemy);
        let places = found.map(|held| (held.item.place, held.bounds().map(|b| b.center())));
        Some(GizmoTarget { what: None, place: selection_place(places, choice)?, can_be_scaled })
    }

    fn apply(&mut self, drag: &Drag<Option<ToolTarget>>) -> Result<()> {
        let scene = &self.scene;
        let objects = self.dragging.get_or_insert_with(|| {
            let drawn = scene.drawn.read();
            drawn
                .selected
                .iter()
                .copied()
                .filter(|id| drawn.objects.get(id).is_some_and(|o| drawn.visible(o)))
                .collect()
        });
        let value = |pose: Transform| Local { position: pose.position, rotation: pose.rotation, scale: pose.scale };
        let (from, to) = (value(drag.from), value(drag.to));
        let result = scene.stage.host.edit_project(scene.project, |project| {
            project.take_back()?;
            let maps = project.parts.get::<MapSession>()?;
            let mut moved = Vec::new();
            for &id in objects.iter() {
                let map = maps.map_of(id)?;
                if map.view() != scene.view {
                    return Ok(());
                }
                let places = Places::of(project, map);
                moved.push((id, places.project_gizmo_delta(id, &from, &to)?));
            }
            let Some(step) = set_transforms(project, &moved, drag.mode == GizmosMode::Scale)? else { return Ok(()) };
            if drag.is_over {
                step.run(project)?;
            } else {
                project.live(step.history(), Box::new(step))?;
            }
            Ok(())
        });
        if drag.is_over {
            self.dragging = None;
        }
        result
    }
}

impl ViewportOwner for Owner {
    type Target = Option<ToolTarget>;

    fn add_live_passes(
        &mut self,
        _: &sb_render::viewport_host::Stage,
        pipeline: &mut sb_render::scene_pipeline::ScenePipeline,
    ) {
        pipeline.add_pass(Box::new(super::icons::Pass::new(&self.scene)));
    }

    fn advance(&mut self, now: Instant, camera: &mut ViewportCamera, settings: &ViewportSettings) -> Change {
        let mut moved = self.scene.animation.advance(now);
        let view = camera.view(settings);
        let mut effects = Vec::new();
        for tool in self.scene.tools.all() {
            let change = tool.advance(self.scene.view, &self.scene.stage, now, &view, &mut effects);
            if change == Change::Moving || moved == Change::None {
                moved = change;
            }
        }
        if effects != self.effects {
            self.effects = effects;
            if moved == Change::None {
                moved = Change::Still;
            }
        }
        let drawn = self.scene.drawn.read();
        let lights = drawn.lights.clone();
        if Arc::ptr_eq(&lights, &self.lights) && Arc::ptr_eq(&drawn.environment, &self.environment) {
            return moved;
        }
        self.environment = drawn.environment.clone();
        self.lights = lights;
        if moved == Change::Moving {
            moved
        } else {
            Change::Still
        }
    }

    fn surroundings(&self, eye: sb_io::Vector3, settings: &ViewportSettings) -> Surroundings<'_> {
        let lighting = self.environment.selected.as_ref().map(|s| &s.light);
        let lights = self.table.as_ref().map(|table| {
            let (count, range) = lights::upload(
                table,
                &self.lights,
                eye,
                Features::new(settings, self.scene.stage.options.game, true),
                settings,
                lighting,
            );
            *self.scene.lamp_counts.lock() = (count, range.count);
            range
        });
        Surroundings {
            lighting,
            nav_volume_slice: self.scene.slice.read().uniform(),
            lights: &self.effects,
            part_lighting: &self.environment.part_lighting,
            cube_texture: self.environment.cubes.as_deref().unwrap_or(&|_| None),
            tables: LightTables {
                lights,
                volumes: self.environment.irradiance.as_ref().map(|v| v.tables()),
                lightmaps: self
                    .environment
                    .lightmaps
                    .as_ref()
                    .map_or(0, |m| m.start(self.scene.stage.options.game, settings, lighting)),
            },
            ..Default::default()
        }
    }

    fn holds_camera(&self) -> bool {
        self.scene.playback.active()
    }

    fn walk(&mut self, walk: &mut Walk) -> bool {
        let scene = &self.scene;
        if self.holds_camera() {
            return false;
        }
        scene.tools.all().iter().any(|tool| tool.walk(&scene.stage.host, scene.project, scene.view, walk))
    }

    fn is_painting(&self) -> bool {
        let scene = &self.scene;
        scene.tools.all().iter().any(|tool| tool.is_painting(&scene.stage.host, scene.project, scene.view))
    }

    fn use_tools(&mut self, tools: &mut ToolFrame) -> bool {
        if self.is_painting() {
            self.pressed_icon = None;
        } else if let Some(released) = super::icons::capture(&self.scene, tools, &mut self.pressed_icon) {
            if let Some((id, center)) = released {
                *self.scene.cursor.lock() = Some(Cursor { ray: tools.ray, object: Some(id), point: Some(center) });
                self.select(SelectMode::of_click(tools.input), &[id]);
            }
            return true;
        }
        let scene = &self.scene;
        if tools.can_pick && tools.input.is_mouse_released(MousebindId::Viewport_Picking_Action) {
            let hit = tools.eye.look(tools.input.pointer, PickFrom::All);
            let point = hit.as_ref().and_then(|hit| hit.point);
            let object = hit.and_then(|hit| hit.selects).and_then(|id| self.object(id)).map(|(id, _)| id);
            *scene.cursor.lock() = Some(Cursor { ray: tools.ray, object, point });
        }
        scene.tools.all().iter().any(|tool| tool.use_tools(&scene.stage.host, scene.project, scene.view, tools))
    }

    fn target(&mut self, settings: &ViewportSettings) -> Option<GizmoTarget<Self::Target>> {
        self.place(GizmoChoice::of(settings))
    }

    fn selection(&mut self, settings: &ViewportSettings) -> Option<Transform> {
        self.place(GizmoChoice { space: GizmosSpace::Local, ..GizmoChoice::of(settings) }).map(|target| target.place)
    }

    fn drag(&mut self, drag: &Drag<Self::Target>) {
        if let Some(what) = drag.what {
            let scene = &self.scene;
            let drag = Drag { what, mode: drag.mode, from: drag.from, to: drag.to, is_over: drag.is_over };
            for tool in scene.tools.all() {
                if tool.drag(&scene.stage.host, scene.project, scene.view, &drag) {
                    break;
                }
            }
            return;
        }
        if let Err(error) = self.apply(drag) {
            tracing::warn!("Couldn't move objects of the map: {error}");
        }
    }

    fn object(&self, selectable: SelectableId) -> Option<(u32, ObjectKind)> {
        let id = u32::try_from(selectable.0).ok()?;
        let drawn = self.scene.drawn.read();
        let held = drawn.objects.get(&id)?;
        drawn.visible(held).then_some((id, held.item.kind))
    }

    fn select(&mut self, mode: SelectMode, found: &[u32]) {
        let mode = match mode {
            SelectMode::Replace => list::SelectMode::Replace,
            SelectMode::Add => list::SelectMode::Add,
            SelectMode::Toggle => list::SelectMode::Toggle,
        };
        let scene = &self.scene;
        let result =
            scene.stage.host.edit_project(scene.project, |project| session::select(project, scene.view, found, mode));
        if let Err(error) = result {
            tracing::warn!("Couldn't select objects of the map: {error}");
        }
    }
}
