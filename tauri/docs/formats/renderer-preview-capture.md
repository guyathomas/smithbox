# Previews and captures (renderer-preview-capture)

Pictures that are drawn for something other than the screen. The C# is `Renderer/Model Preview/*.cs`,
`Renderer/Scene/{ViewportSnapshot,MaterialOracleCapture}.cs` and `Editors/Viewport/Framework/ViewportCapture.cs`.

## Where it is

- `crates/sb-render/src/previews`: `ModelPreviews` keeps the pictures of the models that browsers show. `Studio` draws one thing alone, loaded
  or made. `Picture` is what comes out, with `to_png`.
- `crates/sb-render/src/viewport_host/capture.rs`: `ViewportHandle::capture` takes a picture of what a viewport shows, in any size.
- `presenter::Scene::work`: what a viewport does without a page. `Viewports::work` asks for it.
- `ViewportCamera::{look_at, orbit}` in `sb-viewport`.

## For those who use it

- **Browsers** (core-preview-tools): make one `ModelPreviews` per project, call `show` with what is on the screen whenever that changes, and ask
  `get` when the callback names a model. It keeps 1000 pictures, and what is on the screen is never let go. Call `clear` after models
  were changed, or a missing one was added.
- **Tools that need a picture** (core-mcp-tools-scene): `ModelPreviews::take` goes before all browsers.
- **Generated meshes**, such as collision: `Studio::draw` with `triangle_part` and `MESH_ANGLE`, on a thread of one's own.
- **A viewport**: `CaptureRequest` says the size, where to put the camera, and whether to hide the grids, regions, collision and the like.
  `is_settled` is false if something was still loading, or the exposure still moving, when the time was up. It waits for what is being
  loaded, not for what nobody has asked for yet.
- `CaptureRequest::images` also gives the numbers of the scene before the effects, for comparisons of materials
  (visual-model-snapshots, C#: the material oracle).
- Every callback is called exactly once, also when the viewport or the project is closed.

## Different from the C#

- **A capture doesn't touch the viewport.** The C# changes the size, camera, settings and filters of the viewport for some frames and puts them
  back, so the user sees it jump, and a crash in between leaves it changed. Here a second pipeline draws the same scene. It costs its
  textures while the capture lasts.
- The effects of a capture therefore start from nothing: smoothing over time and exposure are waited for.
- Previews are drawn on a thread of their own, and not between the frames of the program.
- An unavailable model has a reason, which only captures had.
- A model that isn't on the screen any more stops being loaded and drawn at once.

## Tests

`tests/previews.rs` draws made-up characters of a made-up project, and squares. `tests/viewport_host/capture.rs` takes pictures of a viewport
that no page shows. The camera is checked in `sb-viewport`. The pictures aren't compared with the C#: the scene pipeline is, in its own tests.

## Not checked

Models of a real game, and how long a list of them takes.
