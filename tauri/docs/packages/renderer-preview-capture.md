# Offscreen pictures and model thumbnails

A project task can call `sb_render::capture::capture` with an open viewport ID. It checks the project lease before sending the request to the drawing thread. The presenter services this queue even when the page has no frame credits or is disconnected. Callers can drop a pending capture or cancel their task. Wait for the result outside project locks.

The live view and snapshot have independent camera rectangles and colour targets. A request may substitute a camera or hide helpers. Temporal jitter is off for a single picture. Before each readiness check, `ViewportOwner::advance_capture` applies pending poses and lighting using a camera with the requested dimensions. The owner can set a temporary shot on this camera. An explicit camera in the request takes precedence. Changes to this camera and the settings supplied to `capture_settings` are local to the picture.

Stable captures require twenty quiet checks of scene changes, outstanding loads, geometry uploads and pipeline builds. A busy scene can still return an image with `settled == false` after twenty seconds. Waiting for the editor to finish assembling a scene has its own two-minute timeout.

`SnapshotPixels` stores top-down RGBA8 with no row padding. The `viewport/capture` task returns PNG bytes. A Rust request with `material` enabled also reads the four linear colour, surface, indirect and glow planes as float RGBA. The latter two planes use the GPU's packed 11/11/10 representation and expand with alpha one. Material-specific comparison views and batch automation belong to the Model Editor.

## Thumbnails

`preview::model` accepts a character, asset or map piece identifier. `viewport/model-thumbnail` returns a PNG. An unavailable model produces a `NotFound` error with its identifier. The browser shows individual failure reasons and pauses on a graphics failure until the user retries. The thumbnail service also accepts `PictureOf::Model`. The 256-pixel thumbnails use the C# angle, 60-degree field of view and five percent framing padding. A project keeps up to 1,000 results in FIFO order. The isolated model pool is released after each picture. Clear the cache with `viewport/clear-thumbnails` after asset changes. The `previews-changed` event invalidates pending and cached pictures in each browser for that project. Qualified file paths resolve under `chr`, `obj`, `asset` or `map`. Smaller thumbnails use the texture library’s resizer. `preview::mesh` draws a coloured indexed mesh without a file.

## Checks

`cargo test --locked -p sb-render --lib --test viewport_host capture` exercises packed floats, cancellation, bounds, live and offscreen rendering, the four comparison planes and independent camera overrides. `cargo test --locked -p sb-render --lib preview::` covers file identifiers and eviction. `cargo test --locked -p ed-model --test scene` renders a project character and a tetrahedron and checks reuse, reset and invalid mesh indices. Set `SMITHBOX_REQUIRE_GPU=1` to require GPU tests. The software Vulkan run used lavapipe.
