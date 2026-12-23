# renderer-undo-selection

The crate `sb-viewport`, module `undo_selection`: what is selected in a view with a viewport, how clicks and boxes select, and several edits as one step. No GPU, no window, no commands, no clock. The undo history is that of `sb-edit`; there is no second one.

| Here | C# |
|---|---|
| `selection` | `ViewportSelection` |
| `click_selection` | `ClickSelection` |
| `box_selection` | `BoxSelection` |
| `compound` | `ViewportCompoundAction` |
| `sb_edit::Edit` | `ViewportActionManager`, `ViewportActionHistory`, `UndoStack` |

## Use

- `Selection` belongs in the editor's part of the project, one for each view. It holds ids of the project in the order they were selected. `set`, `add`, `remove`, `retain` and `select(mode, found)` return a `SelectionChange` with `selected` and `deselected`. If it isn't empty, send `ViewChange::Selection` once and redraw only those objects.
- Questions by type: `single_of(|id| ..)`, `iter().filter(..)`. After objects are deleted or a map is unloaded call `retain(|id| exists)`. `goto` is what the list should scroll to; the list takes it out. Setting it doesn't show in a `SelectionChange`, so tell the page yourself.
- `Editor::reveal` calls `selection.set(objects)`, so undo brings the old selection back.
- `BoxSelection::new(editor_id)` and `ClickSelection::default()` belong to the viewport. Each frame, after `input.advance`:
  1. `boxes.update(&input, &rect, is_enabled, now, &mut clicks)`. On `Some(found)`: `selection.select(found.mode, found.find(&view, &settings, objects))`, where `objects` gives `(id, bounds, kind)` of `found.targets`. Do this also when nothing is found, because it can clear the selection.
  2. `clicks.update(&input, now, &boxes)`, only while the viewport has the pointer and the focus, edits aren't refused, and no gizmo or tool uses the mouse. On `Some`: send `pick` to the renderer unless a question is still open, then `selection.select(mode, answer)` if an answer is there. `answer` is an `Option<u32>`; `None` is a click beside everything. A tool that finds what is clicked itself (region icons) uses `SelectMode::of_click(&input)`.
  3. `boxes.outline(&rect)` is the box to draw, with `BOX_FILL_COLOR` over a line of `BOX_LINE_COLOR` and `BOX_LINE_WIDTH`.
- `is_enabled` is the setting `Viewport_Enable_Box_Selection`, but false while a gizmo is dragged, walls are painted, or in the frame of `input.release_all()`. C# doesn't ask for the focus or for paused edits here, only for clicks.
- `clicks.pause(now)` when a gizmo is let go and when a menu entry or a list was used (C#: `DelayPicking`, about 65 calls).
- `viewport_compound(project, label, actions)` gives an action for `project.execute(history, ..)`, or `None` when there is nothing to do. It undoes the first action first, so an action in it has to read the old value when it is made, not when it runs. For actions that can't, and for entries of one list that are named by their index, use `sb_edit::Compound` or `Edit::group`.
- `ObjectKind::Other` is everything that `EntityHelper` puts in none of the groups, such as navmesh parts, `MSB2.Part.WarpCollision`, `MSBD.Part.Protoboss`, events, dummy points and bones.

## The history

`tests/undo_selection/history.rs` has a table with every member of `ViewportActionManager`, `ViewportCompoundAction` and every test of `UndoStackTests.cs`, and the test that shows its rule on the real `sb-edit`.

- Scopes are `Changes::docs`. `EditLockReason` is `Editor::refuse`; the Model Editor sets it too, although a comment in C# says that only the Map Editor does. The page shows the error where C# writes to the log every 2 s.
- `SetPostExecutionAction` isn't needed. On a compound it has two users (`Entity.cs`: the DS2 position, and a text property of an object), and in the viewport editors it redraws objects or rebuilds lists of references. `Changes::ids` in `doc-changed` names those objects, for the renderer and the lists alike. What an action computes from the data belongs into the action.
- `ActionPerformed` and `AddEventHandler` are `doc-changed`. `LastPerformed` had one user: the Model Editor doesn't mark the model unsaved after an edit of its variant file. Here such an action names the variant's document.
- `ExecuteAppliedAction` runs the action again; `push_done` doesn't.
- `UndoAllAction` is `undo_to` with the oldest step.
- `DeferredAction` (an action that is built when the one before it is done) is `Edit::group`.

## Left out

- `StoreSelection`, `ResetSelection`: nothing calls them, and the stored set is the same object as the selection.
- `GetPlacedEntities`, `GetEntitySelection` and the filters by type: map-entities, with a closure. `ShouldGoto` and `ClearGotoTarget` are `goto`.
- `IsObjectCenterInSelectionBox`: nothing calls it.
- Names such as "Transform {0}" and "Set {0} on {1}" for a compound of transforms or field edits: here an action can't be looked into, so whoever builds the compound gives the label (map-actions, visual-model-edits, renderer-gizmos-grids).
- Asking the renderer, and one question at a time: renderer-viewport-host. Which slots are visible, valid and selectable: renderer-scene-core.

## Bugs of the C#

Kept:

- A compound undoes its actions in the order they were done. That only works because the actions of C# that set a property read the old value when they are made: with two `PropChangeAction` on one field undo gives the value from before both (`quirks.json`, `SameValue`). With an action that reads it when it runs, undo leaves the value between them (`undo.jsonl`, with an action of the generator). `RemoveListEntryAction` is one, but it is never part of a compound. The places that build compounds were not read one by one.
- An object partly beside a perspective image is found from the top left corner of the viewport to its last corner in the image, because `WorldToScreen` puts corners beside the image at (-100000, -100000).
- With the default keys a box needs Alt, and Alt held at the end keeps the old selection. So a box replaces the selection only if Alt is let go before the button. A comment says Ctrl toggles; the code never asks for it.
- In editors other than Map, Model and Time Act a box is drawn but selects nothing.
- A box selects objects that the viewport's filters or the display groups hide (read in the source, not run). `find` takes what it is given, so renderer-scene-core can decide otherwise.

Not kept:

- A gizmo dragged with Alt held also begins a box that never ends. The next click is swallowed, or the next box begins at the old place. Here a drag is forgotten while `is_enabled` is false.
- A pause is lost that is asked for after the last one ran out, but before the viewport's next frame.
- The image begins 3 pixels below its window's top, but a box counts from the window, so it selects what is 3 pixels beside it. Here both count from `ViewportRect`.
- A compound without actions becomes a step "Edit" and clears redo. One whose second action fails keeps the first, without a step.
- Seen while reading: changing a region's shape or a light's type in the properties takes away its outline, although it stays selected.

## Compared

- `IsObjectInSelectionBox`: 36 cameras of all three modes, 32 objects (also empty, turned inside out, infinite and NaN) and 40 boxes, without a tolerance.
- 9 sessions of 550 frames through the C# classes on a viewport without a GPU, with late answers, menus, gizmos, lost focus, other bindings and changing settings: the question to the renderer, the box, the pause and the selected set after each frame. Selected sets are compared as sets: `HashSet` reuses freed places, so its order after a removal says nothing. The time is simulated in C# too.
- 6 sessions of about 95 steps through `ViewportActionManager`: names, values, steps for each map, `CanUndo` and `CanRedo` after each step. Not compared: a history that was set aside while its map was dropped, because `sb-edit` drops those steps and C# keeps them.
- 100,000 objects: `find` allocates nothing; 22 ms in a release build on Linux with 52,000 found.
- Not compared: the line's exact place in pixels (ImGui draws it; its colours and width are compared), and the real `VulkanViewport`, whose order of a frame the generator repeats.

## Check

A second reading of every file, and a throwaway program with random input of its own, through C# and Rust, with 3 seeds. Each seed has:

- 1,344,000 pairs of an object and a box: 700 cameras, also 1 pixel wide or 5000 units away, objects with NaN, infinite and random bits, boxes that end exactly at an object or one float beside it.
- 300 sessions of 700 frames: random keys and buttons, bindings (also none, or several), viewports, settings, answers nobody asked for, and objects of all 650 classes in the parts, events and regions of the MSB formats, and lights. No class belongs to two groups of `EntityHelper`.
- 250 undo sessions with 37,500 steps: compounds up to four deep, empty names and labels, missing and vague actions.

All results were equal. In this program the C# side also forgets a drag while boxes are off and lets a pause that ran out start again, and its window has no 3 pixels too many. Compounds that are empty or fail were left out. The generator covers these five differences.

Found and fixed:

- This report and the code said that undo is wrong in C# when two actions change one value. It isn't for `PropChangeAction`, which was run. But a Rust action that reads the old value when it runs would get it wrong, so the rule is written at `viewport_compound` now.
- `SelectMode::of_click` was private. `RegionIconTool` has the same rules and would have had to copy them.
- The tests missed 8 of 55 faults that were put into the code: the button that ends a box being another than the one that begins it, exactly 3 corners in front, the width of the line, 5 pixels and a little, the order after Ctrl, `redo` not passed on (twice), and the details of a label. Each has a test now. Then 26 faults were tried, those 8 among them, and all were caught.

Left:

- The forward order of undo, because the architecture settles it. Undoing the last action first gives the same for actions that read the old value when they are made, and the right value for the others. Then `viewport_compound` would need no rule.
- Not run: tests on Windows or macOS.
