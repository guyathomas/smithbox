# Shared preview tools

The Model Editor and Map Editor expose the same animation controls. A view owns the active animations. Selecting another object or closing the panel leaves the previous model playing. Each instance gets a separate skin. Instances of the same unedited model can share decoded animations. A replacement clip keeps the model's loop, speed, root movement and attachment controls, including when the next clip cannot be decoded. Stop All also cancels pending idle requests. A direct choice takes precedence over a queued request for the same model.

The map tool can play or hold character and asset poses in batches. Automatic poses on load follow the asset branch of `MapAnimationTool.cs`. Elden Ring and Nightreign extract the animation from the last two digits. A zero is meaningful for an Elden Ring asset listed in the model mask data. The model viewport also animates the node and dummy markers. A pose never modifies a project document.

The shared `Browser.svelte` takes a model category and selection and activation callbacks. It uses project aliases and filters, tracks the shared map folder and file stem for map pieces, and supports keyboard navigation in both list and preview modes. Only visible entries and nearby rows retain image URLs. The viewport's thumbnail service supplies the cache and GPU render.

The map camera recorder saves view samples relative to the map and reapplies the current placement on playback. The editor asks the recorder to finish before releasing the viewport. A failed write retains the take for retry in that project. Playback temporarily takes over camera navigation. Renaming and deleting verify the file version first.

## References and checks

- The C# references are `AnimationPreviewPanel.cs`, `ModelAnimationTool.cs`, `MapAnimationTool.cs`, `ModelPreviewBrowser.cs`, `CameraClip.cs` and `CameraRecordTool.cs`.
- `cargo test --locked -p ed-preview --lib` checks cancellation, filter matching, camera files, transformations, recording and playback.
- `cargo test --locked -p ed-model -p ed-map --test scene` checks the presenter, animated model selection, marker movement, preserved playback controls, restored poses and stale requests.
- `ui/src/lib/preview/tests/thumbnails.test.ts` checks prefetch order, cancellation and image lifetime. `ui/e2e/map-scene.spec.ts` exercises the camera recorder through the headless host.
