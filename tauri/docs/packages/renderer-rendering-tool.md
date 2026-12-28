# Viewport rendering controls

The Rendering panel lives in the common viewport tools menu. Map and model views share display mode, material and lighting options, post processing, shadows, fog, probes and exposure controls. The panel follows the viewport that opened it. It reads the live meter from a completed GPU readback and lists the shadow cascade and rain depth sizes from the last draw.

Map lighting shows the chosen file chain, weather and time, resolved settings and source rows. Selecting an object can expose its GPARAM sub-file or its DrawParam rows. The area list reads additional GPARAMs on demand on a task thread. Changing an override rebuilds the environment. GPARAM save, duplicate and remove operations invalidate active views only after the file changes reach the project filesystem.

Model views share the GPARAM loader and resolve one probe volume around the model origin. The map picker falls back to `m10_00_00_00` and then the first available map with volumes. The scene builds lighting on a worker, leaving only the camera-dependent settings and light application in the frame callback. Preview consumers can supply unsaved GPARAM documents and their versions to the same loader.

## How a viewport supplies its values

The C# references are `ViewportRenderingTool` and `ViewportEnvironment`. The Map and Model editors register
the tool once through `ui/src/lib/viewport/panels/tools.ts`. The shared `RenderingTool.svelte` groups the settings
into sections. Its view identifies the open map, or is null when the editor borrows lighting.
Resource Monitor is available with the developer tools.

- `viewport/look` reads the last frame from `sb-render/src/viewport_ui/look.rs`. `ScenePass::report` records the passes.
- `map/rendering/light` reads the GPARAM and DrawParam choices and volume data from `ed-map/src/scene/rendering/tool`.
- `scene::rendering::Preview` and `Frame` supply borrowed lighting and frame settings. Other editors can
  use their private lighting panels for edited data. See [map lighting](map-lighting.md) for file resolution.

## Checks

- `cargo test -p ed-map --lib rendering` and `cargo test -p ed-map --lib borrows` use C# fixtures for value
  formatting and volume choice. `cargo test -p sb-render --test viewport_host` covers frame reporting.
- `rendering-tool.test.ts` exercises the sections and `map-scene.spec.ts` opens the tool with a synthetic map.
  G99 in [the manual checks](../PROGRESS/to-verify.md) covers the controls with real game files.

- `cargo test -p ed-map --lib scene::` includes the preview fallback and irradiance volume selection cases.
- `cargo test -p ed-map -p ed-model --test scene` checks bindings and live scene workflows.
- `cargo test -p ed-gparam --test gparam_core which_files_are_saved` checks that a failed save leaves the environment intact and a successful save invalidates it.
- `cargo test -p sb-render --test scene_pipeline sun_rain_and_icon_depth` checks that the reported dimensions and draw counts match the GPU passes.
- From `ui`, `pnpm exec vitest run src/lib/viewport/panels/tests/rendering.test.ts` exercises the panel with the real control widgets.
