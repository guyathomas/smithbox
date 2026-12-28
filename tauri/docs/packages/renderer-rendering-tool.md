# renderer-rendering-tool: the look of a viewport

The tool "Viewport Rendering" of the Map and the Model Editor, and the light that an editor without maps borrows from one. C#:
`ViewportRenderingTool`, `ViewportEnvironment`.

## Where

- `ui/src/lib/viewport/panels/RenderingTool.svelte`, with a file for each section in `rendering/`. It gets the viewport, the project, and the view of the
  Map Editor, or `null` in an editor that borrows light. Nearly all it changes are settings, which the viewports follow by themselves.
- `sb-render/src/viewport_ui/look.rs`, `viewport/look`: how the last picture was lit. The passes of the scene say it in `ScenePass::report`.
- `ed-map/src/scene/rendering`, `map/rendering/light`: the files, weathers, times and rows that can be chosen, the volumes, and what the files say.
- `ed-map/src/lighting/environment.rs` chooses the map and the volume that are borrowed. `ed-map/src/scene/environment.rs` has `EnvironmentLight`.
- The grids and the list of resources are tools of both editors too (`editors/{map,model}/scene/panels.ts`). The resources only show with the developer tools.

## For other packages

- An editor with a viewport but without maps uses `EnvironmentLight` as `ed-model/src/scene/owner.rs` does: its `options(game)` for the viewport,
  `advance()` before each picture, `surroundings()` for the picture. Then it registers `RenderingTool` with `view={null}`. visual-fx-viewport and
  script-tae-playback need that.
- script-gparam-viewport has a light of its own: the GPARAM that is edited. The tool needs a source for that, in place of `map/rendering/light`.
- maptools-live-preview: the section for the lights of BTL files sets what is needed, but nothing gathers those lights yet.

## Different on purpose

- One tool with sections to open. In the C# each section is a tool of its own.
- The number of cubes that are loaded for Demon's Souls is left out, and so is the number of textures of volumes on the graphics card.
- The state of the picture is read twice a second.
- The button for the irradiance volume IDs is left out: that tool is switched off in the C# as well.
- Files of other areas say so after their name, instead of standing under a heading.
- The count of BTL lights has one number, not how many of those in range are used.

## Tests

`cargo test -p ed-map --lib rendering` and `borrows`: number formats and the volume in the middle are compared with the C#
(`parity-app/Generators/MapLighting.cs`). `sb-render --test viewport_host panels`: the state of a picture. `rendering.test.ts`: the tool with a backend that
stands in for Rust. `map-scene.spec.ts` opens it in the program with a made-up map. No real game was opened.
