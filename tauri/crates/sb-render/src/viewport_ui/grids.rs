use sb_contract::event::{ViewportChange, ViewportChanged};
use sb_contract::{App, AppError, Event, Registry, Result};
use sb_io::Vector3;
use sb_settings::{Settings, ViewportGridSettings};
use sb_viewport::{set_grid_place, GridEditor, GridKind, GridTool, Transform};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::find;
use crate::presenter::ViewportId;
use crate::viewport_host::{edit_settings, GridTools, ViewportHandles};

pub fn register(r: &mut Registry) {
    r.app_query("viewport/grids", state);
    r.app_edit("viewport/set-grid", set);
}

/// The grids of a viewport's editor. What all grids share is in the settings. After a `viewport-changed` event of `Grids`
/// and after `settings-changed` it can be different.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct GridsState {
    /// The one that is edited, and that a drag with Ctrl snaps to
    pub current: GridKind,
    /// The handles move the current one instead of the selection
    pub moving: bool,
    pub grids: Vec<GridState>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GridState {
    pub grid: GridKind,
    pub visible: bool,
    pub position: [f32; 3],
    /// In degrees
    pub rotation: [f32; 3],
    /// Red, green and blue from 0 to 1
    pub color: [f32; 3],
    pub square_size: f32,
    /// On each side of the middle
    pub squares: i32,
    /// From side to side
    pub width: f32,
    pub follows_camera: bool,
}

impl GridState {
    fn of(grid: GridKind, settings: &ViewportGridSettings) -> Self {
        let parts = |v: sb_settings::Vector3| [v.x, v.y, v.z];
        Self {
            grid,
            visible: settings.Display,
            position: parts(settings.Position),
            rotation: parts(settings.Rotation),
            color: parts(settings.Color),
            square_size: settings.SectionSize,
            squares: settings.Size,
            width: 2.0 * settings.Size as f32 * settings.SectionSize,
            follows_camera: settings.FollowCamera,
        }
    }
}

fn editor_of(app: &App, viewport: ViewportId) -> Result<GridEditor> {
    let grids = find(app, viewport)?.options().grids;
    grids.ok_or_else(|| AppError::invalid("The viewport has no grids"))
}

fn state(app: &App, viewport: ViewportId) -> Result<GridsState> {
    let editor = editor_of(app, viewport)?;
    let tool = app.shared.get::<GridTools>().of(editor);
    let settings = app.shared.get::<Settings>();
    let grids = editor.grids(&settings);
    Ok(GridsState {
        current: tool.current(),
        moving: tool.is_moving(),
        grids: GridKind::ALL.into_iter().map(|kind| GridState::of(kind, kind.of(grids))).collect(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum GridChange {
    /// Works with it from now on. If another one was being moved, that ends.
    Select,
    Visible {
        on: bool,
    },
    /// The handles move it, or no longer. It is selected and shown for that.
    ToggleMoving,
    MoveToSelection,
    /// Turns it as the selection
    AlignToSelection,
    ResetPosition,
    ResetRotation,
    Color {
        color: [f32; 3],
    },
    /// At least 0.001
    SquareSize {
        size: f32,
    },
    /// At least 1
    Squares {
        count: i32,
    },
    FollowsCamera {
        on: bool,
    },
}

#[derive(Debug, Deserialize, TS)]
pub struct SetGrid {
    pub viewport: ViewportId,
    pub grid: GridKind,
    pub change: GridChange,
}

fn set(app: &mut App, SetGrid { viewport, grid, change }: SetGrid) -> Result<()> {
    let editor = editor_of(app, viewport)?;
    if matches!(change, GridChange::MoveToSelection | GridChange::AlignToSelection) {
        return place_at_selection(app, viewport, editor, grid, change);
    }
    let mut tool = app.shared.get::<GridTools>().of(editor);
    let before = tool.clone();
    let changed = edit_settings(&app.shared, |settings| {
        let grids = editor.grids_mut(settings);
        match change {
            GridChange::Select => tool.select(grid),
            GridChange::Visible { on } => tool.set_visible(grids, grid, on),
            GridChange::ToggleMoving => {
                tool.select(grid);
                tool.toggle_moving(grids);
            }
            other => other.write(grid.of_mut(grids)),
        }
    });
    if let Some(event) = changed {
        app.emit(event);
    }
    if tool != before {
        show_tool(app, editor, tool);
    }
    Ok(())
}

/// Tells each viewport that has the tool
fn show_tool(app: &App, editor: GridEditor, tool: GridTool) {
    app.shared.update(|tools: &mut GridTools| *tools.of_mut(editor) = tool);
    let handles = app.shared.get::<ViewportHandles>();
    for id in handles.with_grids(editor) {
        if let Some(handle) = handles.get(id) {
            handle.changed();
        }
        app.emit(Event::ViewportChanged(ViewportChanged { viewport: id.0, change: ViewportChange::Grids }));
    }
}

impl GridChange {
    fn write(self, grid: &mut ViewportGridSettings) {
        match self {
            Self::ResetPosition => set_grid_place(grid, Some(Vector3::ZERO), None),
            Self::ResetRotation => set_grid_place(grid, None, Some(&Transform::default())),
            Self::Color { color: [red, green, blue] } => grid.Color = sb_settings::Vector3::new(red, green, blue),
            // The smallest that is drawn
            Self::SquareSize { size } => grid.SectionSize = size.clamp(0.001, f32::MAX),
            Self::Squares { count } => grid.Size = count.max(1),
            Self::FollowsCamera { on } => grid.FollowCamera = on,
            Self::Select
            | Self::Visible { .. }
            | Self::ToggleMoving
            | Self::MoveToSelection
            | Self::AlignToSelection => {}
        }
    }
}

/// The editor knows where its selection is, and is asked on the viewport's thread
fn place_at_selection(
    app: &App,
    viewport: ViewportId,
    editor: GridEditor,
    grid: GridKind,
    change: GridChange,
) -> Result<()> {
    find(app, viewport)?.move_camera(move |order| {
        let Some(place) = (order.selection)() else {
            return tracing::error!("No object selected.");
        };
        order.edit = Some(Box::new(move |settings| {
            let grid = grid.of_mut(editor.grids_mut(settings));
            match change {
                GridChange::AlignToSelection => set_grid_place(grid, None, Some(&place)),
                _ => set_grid_place(grid, Some(place.position), None),
            }
        }));
    });
    Ok(())
}
