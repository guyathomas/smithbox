# renderer-gizmos-grids

The handles that move, turn and scale things in a viewport, and the grids. The module `gizmos` of `sb-viewport` calculates: it has no GPU
and no window. `sb-render/src/gizmos_grids.rs` draws.

| Here | C# |
|---|---|
| `Gizmo`, `GizmoFrame`, `Drag` | `Gizmos` |
| `gizmos/drag.rs` | `GizmoHelper`, and the drag of `Gizmos.Update` |
| `HandleShape`, `Axis` | `DbgPrimGizmo*`, `HandleHoveredAxis` |
| `GizmoChoice` | `GizmoState` |
| `GizmoTarget` and the `Drag` that comes back | `IGizmoTarget` |
| `selection_place`, `without_children` | `SelectionGizmoTarget` |
| `GridTool`, `GridKind`, `GridEditor`, `grid_place`, `set_grid_place` | `ViewportGridConfig`, `ViewportGridMovement`, `ViewportGridGizmoTarget`, the buttons of `ViewportGridTool` |
| `GridPlane`, `sb_render::gizmos_grids::GridProxies` | `ViewportGrid` |
| `sb_render::gizmos_grids::GizmoProxies` | `TranslationGizmo`, `RotationGizmo`, `ScaleGizmo` |

## Use

Each viewport has a `Gizmo<T>` and a `GizmoProxies` in its overlay scene. `T` says what is dragged: the selection, a grid, or what a tool
has picked. In every frame, after `input.advance` and the camera:

1. Choose the target. C# asks in this order: the grid that is being moved (`GridTool::moving_place`, only while its editor has the focus),
   what a tool has picked, then the selection (`selection_place`). `None` when there is nothing to move.
2. `gizmo.update(&frame, target)`. On `Some(drag)`, show `drag.to` for `drag.what`; when `drag.is_over`, make it an edit and call
   `ClickSelection::pause`. For the selection, both are done for the objects of `without_children`, with the function of the editor that
   takes `from` and `to` (`project_gizmo_delta` in `ed-map`, `model_edits::transform` in `ed-model`). The edit has the scale in it only if
   `drag.mode` is `Scale`. For a grid it is `GridTool::drag`, without undo.
3. Clicks and boxes only while `!gizmo.is_dragging()`.
4. `proxies.show(gizmo.view(), &settings)`, and `GridProxies::show` for each of the three grids. Both do nothing while nothing changes.

`selection_place` with `GizmosSpace::Local` is the place that "Move Grid to Selection" and "Align Grid to Selection" take, for
`set_grid_place`. `GizmoChoice::after_keys` is for the shortcuts, in the frames in which a viewport has the focus.

Grids are saved with the settings. `GridTool` isn't saved, and there is one for each editor.

## Left to renderer-viewport-ui

The menu of the handles (`GizmoState.OnMenu`) and the section of the grids in the tool window (`ViewportGridTool.OnToolWindow`). They are
pages here, and need the viewport's commands. The limits of their fields are 0.01 to 5 for the size, 0 to 90 for the step, at least 0.001
for a square and 1 for the number of squares. "Moving" and "snapping" beside a grid are `is_moving` and `snap_grid`.

## Different from the C#

- The pointer finds the handles where they are now. C# looks where they were drawn in the frame before, so after a click on another object
  the handles are for one frame where the last one was.
- A drag that has no answer leaves the thing where it was. It happens when the pointer looks along the arrow, or along the plane that is
  dragged. C# makes a position that isn't a number out of the first, which would go into the map, and takes the place of the camera for the
  second.
- In the frame that ends a drag, the handles stay where the drag ended and none is lit. C# asks the target again. One frame later both do
  the same.
- When a single object is selected, C# also keeps the matrix that a transform may have besides its position. No object that is dragged has
  one.
- `GizmosOrigin::Parent` does what `World` does, as in the C#, where nothing offers it.

## Checked

`parity-app/Generators/RendererGizmosGrids.cs` runs the classes of the application, without a window:

- the triangles of the 12 handles, and their colours;
- 60 sessions of 40 frames in which somebody points at handles, drags them, holds Ctrl and lets go, in all three views, also with a
  viewport that isn't active or doesn't take edits. In every frame: the target's place, the handles' matrix, which one is lit;
- the handles' place for 120 selections, and which objects a drag moves itself;
- 20 sessions with the grid tool, and 120 grids as they are drawn.

`tests/gizmos/differences.rs` has a test for each of the first two differences, for a target that changes during a drag, and for the keys. How a drag feels in the
program can only be tried with the first viewport.
