# Animations, model previews and recorded cameras

The Model and Map editors share [preview controls](../packages/core-preview-tools.md). Their C# references are
`Editors/Common/Tools/{AnimationPreviewPanel,ModelPreviewBrowser,AssetBrowserTool}.cs` and
`Editors/Common/Camera Clips/CameraClip.cs`.

## Playing an animation

Create an `ed_preview::animation::Controller` for the viewport's stage and use `select` to tell
`ui/src/lib/preview/AnimationPanel.svelte` which `Target` to show. Changing the selection leaves other actors playing.
Call `advance` with the frame clock. `with_animator` reads the current pose, and `adjust` changes it.
The [renderer](renderer-animation.md) keeps the pose and skin separate for each actor.

A queued animation uses a `Ticket`. Check that the request is current before publishing a result from a loading task.
A direct choice supersedes a pending request for that actor. Stopping all animations also cancels queued requests.

## Browsing models

`preview/browser/models` in `crates/ed-preview/src/browser.rs` resolves the model name, file stem and shared map
folder from the open project. `Browser.svelte` supports keyboard navigation in list and thumbnail modes.
`thumbnails.ts` manages the visible rows, nearby requests and the lifetime of the image URLs.
See [preview capture](renderer-preview-capture.md) for the renderer's cache and invalidation commands.

## Recorded cameras

The Map recorder and Cutscene importer share `ed_preview::clips::{CameraClip, Store}`.
`Store::for_game` reads `Camera Clips/<game>` under the application's data root and the C# application's
`.smithbox` folder beside the executable. New recordings use the current application's directory.
Two files of the same name can coexist. Keep the complete `ClipFile` returned by the list, including its revision.
A changed recording needs a fresh selection before it can be imported, renamed or removed.
Renaming a legacy recording moves it to the current directory. The previous version is archived.

`CameraClip::sample` returns no sample for an empty recording. The Cutscene conversion uses
`sample_or_origin` when it requires a default camera. Files may contain null values for optional metadata.

## Checks

- `cargo test --locked -p ed-preview --lib` checks request precedence, filtering, storage and playback.
  The camera fixture from `parity-app/Generators/CorePreviewTools.cs` covers eight clips at fourteen times each
  and the results of smoothing.
- `cargo test --locked -p ed-cutscene --test cutscene_core` checks conversion into cutscene keys.
- `ui/src/lib/preview/tests/thumbnails.test.ts` checks prefetch order, cancellation and image lifetime.
