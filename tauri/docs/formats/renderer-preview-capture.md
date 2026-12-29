# Previews and captures

The C# references are `Renderer/Model Preview/*.cs`, `Renderer/Scene/{ViewportSnapshot,MaterialOracleCapture}.cs`
and `Editors/Viewport/Framework/ViewportCapture.cs`.

## Model previews

Use `sb_render::preview::model` from a project task or `viewport/model-thumbnail` from the page.
The thumbnail task returns a PNG or reports `NotFound` for an unavailable model. After model files change,
invalidate the project cache with `viewport/clear-thumbnails`. `preview::mesh` draws generated indexed geometry
without a model file. See [shared browsers](core-preview-tools.md) for request ordering and cancellation.

## Viewport snapshots

`sb_render::capture::capture` takes a viewport ID and a `CaptureRequest`. Wait for the result outside the
project lock. The drawing thread can service a capture while the page is disconnected.
Use `ViewportCamera::look_at` or `orbit` to set up a camera override. The explicit camera takes precedence
over the shot prepared by the viewport owner.

The snapshot uses independent targets and exposure. The live camera, rectangle and frame credits are preserved.
`hide_helpers` temporarily filters out grids, collision, navigation meshes, regions and editor markers.
After drawing, the renderer restores the live filter. Check `Captured::settled` before using the result as a
reference image. `viewport/capture` returns PNG bytes. Rust callers can also request the four material planes
with `CaptureRequest::material`.

## Checks

`cargo test --locked -p sb-render --lib --test viewport_host capture` checks camera overrides, cancellation
and readback. `cargo test --locked -p ed-model --test scene` exercises generated geometry and model thumbnails.
See [offscreen pictures](../packages/renderer-preview-capture.md) for cache limits, readiness and pixel formats.
