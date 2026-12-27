# Animations, pictures of models and recorded cameras (core-preview-tools)

What several editors show beside their own things. The C# is `Editors/Common/Tools/{AnimationPreviewPanel,ModelPreviewBrowser,AssetBrowserTool}.cs`
and `Editors/Common/Camera Clips/CameraClip.cs`.

## Where it is

- `crates/ed-preview/src/animations`: `AnimationPreviews` plays animations on the objects of one viewport.
- `crates/ed-preview/src/model_previews.rs`: the pictures of models for the page, and the `Thumbnails` of model files.
- `crates/ed-preview/src/camera_clips.rs`: `CameraClip` and `ClipStore`, the folder that they are saved in. The Cutscene Editor uses it.
- `ui/src/lib/preview`: `AnimationPanel`, `ModelPreviewGrid` and `AssetBrowser`.

## For those who use it

- **An editor with a viewport**: make one `AnimationPreviews::new(&stage)` and keep it in the `ViewportOwner`.
  - Call `update` with the seconds since the last picture in `advance`. It says which objects moved, so that what hangs on them can follow,
    and whether anything still plays.
  - `show` says which object the panel is about. An `AnimatedObject` names the model, its file, its mesh, and what it wears.
  - `queue` plays without the panel, such as the idle of every enemy: it is given the animations and picks one. The last call for an
    object counts.
  - Something that hangs on a bone (`AnimatedPart::attachment`) moves with it. `attach` hangs it on another bone, as when a weapon changes
    hands, and `reset_attachment` puts it back.
  - `with_animator` reaches the `Animator` for layers and root motion. Call `refresh` after a change that has to be seen at once.
  - Drop nothing by hand: an object whose mesh is gone is forgotten.
- **The page of that editor**: `<AnimationPanel {viewport} />`.
- **Lists of models**: `<ModelPreviewGrid {entries} label=… onactivate=… />`, or `<AssetBrowser hint=… onactivate=… />` for all assets of the game.
- **After models were saved**: `preview/models/clear`.
- **Recorded cameras**: `ClipStore::new`. `save` changes the name to one that a file can have.

## Different from the C#

- The panel's list isn't sent again while an animation plays; only the time is read, ten times a second.
- Pictures are asked for in the order of the list: what is on the screen, then the 50 on each side. What another browser shows isn't forgotten.
- The arrow keys, Home, End and the page keys move in the grid and the lists, and Enter does what a double click does.
- Where nothing can be drawn, the grid says why. The C# has one text for a missing Vulkan renderer.
- Clips are written to the folder of this program and also read from that of the C# one. Renaming an old one moves it here. A clip that can't be
  read is left out with a line in the log.
- Weapons that hang on a bone are put back exactly where they were when the animation stops.

## Checked

- `parity-app/Generators/CorePreviewTools.cs`: eight clips, their cameras at 14 times each, and each one smoothed. All equal to the bit on Linux.
- `tests/previews`: a body with armor and a weapon plays a real animation of Elden Ring's `c2000` set, and the weapon follows its bone. The
  panel's commands, the pictures of a small project, and the saved clips.
- `ui/src/lib/preview/tests`: the three components with made-up answers.

## Not checked

- Nobody has seen it with a game yet. No editor uses the panel or the grid before wave 5.
