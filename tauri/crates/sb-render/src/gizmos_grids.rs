//! Draws the handles that move, turn and scale things, and the grids. `sb_viewport::gizmos` knows where they are and what a drag does.
//!
//! See `docs/formats/renderer-gizmos-grids.md`.

use std::sync::Arc;

use sb_io::{Matrix4x4, Vector3};
use sb_settings::{GizmosMode, RenderFilter, ViewportGridSettings, ViewportSettings};
use sb_viewport::{Axis, GizmoView, GridPlane, HandleShape};

use crate::basic_shaders::DebugMaterial;
use crate::debug_primitives::{Primitive, PrimitiveLook, PrimitiveProxy, Shape};
use crate::gpu_core::OutOfMemory;
use crate::mesh_proxies::MeshScene;
use crate::scene_core::{DrawOrder, SceneResources};

/// The kind of the grids, which no other kind is and no menu has
pub(crate) const GRIDS: RenderFilter = RenderFilter(1 << 27);

/// The handles of a viewport. Dropping them takes them out.
pub struct GizmoProxies {
    handles: Vec<Handle>,
    /// With the colours of x, y and z and those of what the pointer is over, so that nothing is done while all stays the same
    drawn: Option<(Option<GizmoView>, [Colors; 3])>,
}

struct Handle {
    mode: GizmosMode,
    axis: Axis,
    proxy: PrimitiveProxy,
}

type Colors = [[u8; 4]; 2];

impl GizmoProxies {
    /// `overlay` is the scene of what is drawn over the picture
    pub fn new(resources: &Arc<SceneResources>, overlay: &Arc<MeshScene>) -> Result<Self, OutOfMemory> {
        let mut handles = Vec::new();
        for mode in [GizmosMode::Translate, GizmosMode::Rotate, GizmosMode::Scale] {
            for (axis, shape) in HandleShape::all(mode) {
                let primitive = Primitive::new(resources, &Shape::triangles(shape.drawn.iter().copied()))?;
                let look = PrimitiveLook { visible: false, ..Default::default() };
                handles.push(Handle { mode, axis: *axis, proxy: PrimitiveProxy::new(overlay, &primitive, look) });
            }
        }
        Ok(Self { handles, drawn: None })
    }

    /// What is drawn for each handle
    pub fn looks(&self) -> impl Iterator<Item = (GizmosMode, Axis, PrimitiveLook)> + '_ {
        self.handles.iter().map(|handle| (handle.mode, handle.axis, handle.proxy.look()))
    }

    /// In every frame, with [`Gizmo::view`](sb_viewport::Gizmo::view)
    pub fn show(&mut self, view: Option<GizmoView>, settings: &ViewportSettings) {
        let color = |color: sb_settings::Vector3| rgba([color.x, color.y, color.z], 1.0);
        let colors = [
            [settings.Viewport_Gizmo_X_Base_Color, settings.Viewport_Gizmo_X_Highlight_Color].map(color),
            [settings.Viewport_Gizmo_Y_Base_Color, settings.Viewport_Gizmo_Y_Highlight_Color].map(color),
            [settings.Viewport_Gizmo_Z_Base_Color, settings.Viewport_Gizmo_Z_Highlight_Color].map(color),
        ];
        if self.drawn == Some((view, colors)) {
            return;
        }
        self.drawn = Some((view, colors));
        for Handle { mode, axis, proxy } in &self.handles {
            let Some(view) = view.filter(|view| view.mode == *mode) else {
                if proxy.look().visible {
                    proxy.change(|look| look.visible = false);
                }
                continue;
            };
            let [color, highlight] = match axis.main() {
                Axis::X => colors[0],
                Axis::Y => colors[1],
                _ => colors[2],
            };
            proxy.change(|look| {
                look.visible = true;
                look.world = view.world;
                look.material.color = color;
                look.highlight = highlight;
                look.selected = view.hovered == Some(*axis);
            });
        }
    }
}

/// A grid in a scene. C#: `ViewportGrid`.
pub struct GridProxies {
    grid: PrimitiveProxy,
    /// The same grid where something hides it, fainter
    hidden: PrimitiveProxy,
    drawn: [Option<Drawn>; 2],
}

type Drawn = (Matrix4x4, DebugMaterial);

impl GridProxies {
    pub fn new(resources: &Arc<SceneResources>, scene: &Arc<MeshScene>) -> Result<Self, OutOfMemory> {
        let plane = Primitive::new(resources, &Shape::grid())?;
        let proxy = |only_hidden| {
            let order = DrawOrder::BeforeTransparent;
            let look = PrimitiveLook {
                order,
                only_hidden,
                visible: false,
                can_be_clicked: false,
                filter: GRIDS,
                ..Default::default()
            };
            PrimitiveProxy::new(scene, &plane, look)
        };
        Ok(Self { grid: proxy(false), hidden: proxy(true), drawn: [None; 2] })
    }

    /// What is drawn for the grid, and for where it is hidden
    pub fn looks(&self) -> [PrimitiveLook; 2] {
        [self.grid.look(), self.hidden.look()]
    }

    /// In every frame. `grid` is `None` while its editor hasn't the focus. `camera` is where the camera is.
    pub fn show(&mut self, grid: Option<&ViewportGridSettings>, settings: &ViewportSettings, camera: Vector3) {
        let looks = grid.filter(|grid| grid.Display).map_or([None; 2], |grid| looks(grid, settings, camera));
        for ((new, drawn), proxy) in looks.into_iter().zip(&mut self.drawn).zip([&self.grid, &self.hidden]) {
            if new != *drawn {
                *drawn = new;
                proxy.change(|look| {
                    look.visible = new.is_some();
                    if let Some((world, material)) = new {
                        (look.world, look.material) = (world, material);
                    }
                });
            }
        }
    }
}

/// How the grid is drawn, and how where it is hidden, if it is to be seen there
fn looks(grid: &ViewportGridSettings, settings: &ViewportSettings, camera: Vector3) -> [Option<Drawn>; 2] {
    let GridPlane { world, cells, offset } = GridPlane::new(grid, camera);
    let opacity = settings.Viewport_Grid_Opacity.clamp(0.0, 1.0);
    let hidden_opacity = settings.Viewport_Grid_Hidden_Opacity.clamp(0.0, 1.0);
    let look = |opacity: f32| {
        let material = DebugMaterial {
            color: rgba([grid.Color.x, grid.Color.y, grid.Color.z], opacity),
            grid_cells: cells as f32,
            fade_distance: settings.Viewport_Grid_Fade_Distance.max(0.0),
            axis_lines: settings.Viewport_Grid_Display_Axis_Lines,
            major_interval: settings.Viewport_Grid_Major_Line_Interval.clamp(0, i32::from(u16::MAX)) as u16,
            offset,
            line_width: settings.Viewport_Grid_Line_Width.clamp(0.25, 8.0),
        };
        (world, material)
    };
    [Some(look(opacity)), (hidden_opacity > 0.0).then(|| look(opacity * hidden_opacity))]
}

/// Rounded down, as in the C#
fn rgba([r, g, b]: [f32; 3], opacity: f32) -> [u8; 4] {
    [r, g, b, opacity].map(|part| (part.clamp(0.0, 1.0) * 255.0) as u8)
}
