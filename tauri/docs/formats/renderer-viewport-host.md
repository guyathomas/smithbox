# renderer-viewport-host

A viewport as an editor has it: a scene with its camera, handles, grids, tools and selection, whose pictures the page shows. It joins
what the packages before it made. The module `viewport_host` of `sb-render`.

| Here | C# |
|---|---|
| `ViewportHost` | `VulkanViewport`: `Update`, `Draw`, `UpdateGizmoTarget`, `UpdateGrids` |
| `ViewportOwner` | `IUniverse`, and every `Owner is …` in `VulkanViewport` |
| `Walk` | `IViewportWalker`, `IViewportWalkerHost` |
| `ViewportHandle`, `CameraOrder` | `IViewport`: `FrameBox`, `FitBox`, `FramePosition` and the others that commands call |
| `Graphics`, `Card` | the graphics device of the window |
| `GridTools` | the state of `ViewportGridConfig` that isn't saved |
| `InputReader` | the input snapshot of the window |

## Use

An editor implements `ViewportOwner` and calls `open(host, options, |stage| owner)` in a task. The answer has the `ViewportId` for the page's
`ViewportCanvas` (with `lock={[2]}`, so that the right button turns the camera without end), and the `Stage`:

- `stage.scene` and `stage.overlay` take the proxies of `mesh_proxies` and `debug_primitives`, from any thread. `stage.changes` changes the
  scene in other ways, and marks a load.
- `stage.viewport` is the way for commands: `move_camera(|order| …)`, `camera()` as of the last picture, and `changed()` when something
  that the owner shows has changed and no scene was told. The commands of `renderer-viewport-ui` find it in `ViewportHandles` by its id.
- `close(host, id)` ends it. It doesn't wait, so it can be called with the project locked. `Viewports::close` waits for the viewport's
  thread, which can wait for the project: never call that one with it locked.

The owner is called on the viewport's thread. It answers what is selected, moved and lit; the documentation of the trait has the rest, and
that of the module the order in a frame. `surroundings` is where map lighting, light tables and environment cubes come in: the C#
decides that by editor in the constructor of `VulkanViewport`, here each editor gives its own.

`Graphics::card` opens the graphics card once. When it is lost, its viewports end, their pages are told (`onended`), and the next call
gives another card. Then the page opens its viewport again. What an editor has loaded for the old card is dead: compare the `Card` with
`Arc::ptr_eq`.

## When a picture is drawn

The C# draws all the time. Here only if the page can take a picture and something is new: the camera, the box, a change of the scene, a
texture that arrived, a setting (by the event `settings-changed`), or what the owner says. While Game mode moves its materials, or meshes
wait for the graphics card, it goes on without a pause.

A viewport that isn't shown does nothing at all. Changes that were sent to its scene, and loads, wait until it is shown.

## Different from the C#

- A click whose down and up arrive together counts. The C# loses it, when a frame takes longer than the click.
- A modifier key that was pressed before the viewport had the keyboard is known, because each event of the page names them.
- After a pause the first frame counts 1/60 s, and none more than 1/4 s, so that the camera doesn't jump.
- What a click hits is known at once, not some frames later, and what was sent to the scene until then is in it.
- The grids are shown whenever the viewport is, because a page only shows the viewport of the editor that is open.
- A click in the viewport gives it the keyboard, with any button. In the C# it is the same by ImGui, but for the right and middle button by
  a rule of its own.

Kept: while edits are paused, the camera doesn't move either. A comment in the C# says that it does, but its code needs `CanInteract` for
both.

## Left to others

- The menus, the panels and the text over the picture: [renderer-viewport-ui](renderer-viewport-ui.md). The compass:
  maptools-visibility-overlays.
- Drawing at another size than the canvas, and without a page (`CaptureSize`, `OffscreenCapture`, `Snapshot`):
  [renderer-preview-capture](renderer-preview-capture.md).
- Effects that need several pictures to settle, such as temporal anti-aliasing: the package that adds one has to keep the viewport going
  until it has, or the last picture is the first one.
- Holding the pointer without a button, for walking: the canvas can't yet.

## Checked

There is nothing to run the C# class with: it needs its window and every editor. Its parts were compared before. The tests of this
package draw with a software graphics card and do what a user does: clicks with the modifiers, a box, a drag of an object and of a grid,
turning and walking, paused edits, tools, a load, and a viewport opened as in the program, whose settings change and whose card is lost. How
it feels can only be tried with the first editor that has a viewport.
