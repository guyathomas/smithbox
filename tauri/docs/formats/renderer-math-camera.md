# renderer-math-camera

The crate `sb-viewport`, module `math_camera`: what the renderer, the viewport and the editors calculate with, and the camera. No GPU, no window, no commands. `sb_io::numerics` gained `Plane`. The first crate that uses `sb-viewport` adds it to `[workspace.dependencies]`.

| Here | C# |
|---|---|
| `transform`, `euler` | `Transform`, `EulerUtils`, the angle parts of `MathUtils` and `StudioMath` |
| `bounds`, `frustum`, `ray` | `Veldrid.Utilities` `BoundingBox`, `BoundingFrustum`, `Ray`; the ray functions of `ViewportUtils` |
| `map_boxes` | `BoundingBoxHelper` |
| `projection`, `color` | the rest of `ViewportUtils`; `ColorHelper` |
| `draw_group`, `kinds` | `DrawGroup`; `RenderFilter`, `ModelMarkerType`, `ResourceType` |
| `view_mode`, `camera` | `ViewMode`; `ViewportCamera`, and `FrameBox`, `FitBox`, `FramePosition` of `VulkanViewport` |
| `viewport_rect`, `camera_view` | `MouseInViewport`; `WorldToScreen`, `GetRay`, and `Unproject` of the map tools |
| `input` | `InputManager`: the state of a frame and the questions about it |

## Use

- Each frame: `input.advance(&InputFrame { dt, pointer, motion, wheel, changes })`, then, while the viewport takes input, `camera.update(&input, &settings)`. It returns `CameraUpdate { is_busy, capture, settings }`.
- `capture` is `Some` while the camera is turned: lock the pointer. When it is `None` again, free it and put it back at that position. Keep calling `update` until then. After `input.release_all()` (focus lost) call `update` once more.
- `settings` is a `SettingsChange`: `apply` it to the settings and save them, if it isn't empty.
- `camera.view(&settings)` gives a `CameraView` with the matrices, `frustum()`, `world_to_screen()`, `ray()` and `point_at()`. Take it after `update` and use it for the whole frame. Draw with `drawn_view`, pick with `view`. A depth that is read back later belongs to the `CameraView` it was drawn with, so keep that one.
- `ray.transform(&inverse_of_world)` gives the ray in the space of an object. Distances mean the same in both spaces.
- `pointer` is in pixels of the image, from the same corner as `ViewportRect`. `ray` and `world_to_screen` count from the corner of the viewport. A page that gives the pointer in the viewport uses `x = y = 0` for the rect.
- Speeds, sizes, slice and oblique defaults are read from the settings when the camera is made, the rest at use, as in C#.
- Depth is 1 near and 0 far. Clip space has Y up.
- `DisplayGroups::shows(&DrawGroups)` allocates nothing. A map is a `u32` that the project gives out.
- All Euler functions turn about X, then Z, then Y. The `xzy` ones are C#'s second formula for the same rotation: they round differently, and choose other angles when Z is 90 or -90 degrees.

## Left out

- Nothing in `Smithbox.Program` calls these. `Transform`: `ScaleMatrix`, `TranslationMatrix`, `RotationMatrixNeg`, `RotationMatrixXYZ`, the right-handed `CameraViewMatrix`, `Look`, `Up`, `RandomUnit`, `*`, `/`, `-`. `EulerUtils`: every other rotation order. `StudioMath`: `Redistribute`, `EpsEqual`, the point comparisons, `WithinBounds`. `MathUtils.QuaternionToEuler`. `ColorHelper`: `GenerateShades`, `GetSolidColor`. `ViewportUtils`: `RayMeshIntersection`, `RayCastCull`, `RayCylinderIntersection`, `Swap`. `Veldrid.Utilities`: `BoundingSphere`, `FrustumHelpers`, the corner structs, `BoundingFrustum.Contains` for points, spheres and frustums. `ViewportCamera`: `LookAtTransform`, `CameraOrigin`, `CameraTurnSpeedGamepad`.
- `ColorHelper.ApplyColorVariance` never runs in C#, so the setting `Viewport_Wireframe_Color_Variance` does nothing there.
- `RefCount` is `Arc`.
- `IsPressedOrRepeated`, `IsPressed_IgnoreModifiers` and `HasArrowSelection` serve lists and shortcuts, not the viewport. The page has its own key repeat. In the map editor it is for undo, redo and the keys that move the selection by a step (`TranslateAction`): 0.35 s, then every 0.075 s.
- `RenderScene.ToggleDrawFilter` and `SetDrawFilter`: renderer-scene-core. `Matrix4x4.CreateLookAt` (for looking from the sun): the package that draws shadows, to add to `sb_io::numerics`.
- The JSON form of `InputFrame` isn't needed, because the page sends `InputEvent`. That of `ViewMode` and the others: renderer-viewport-ui, whose commands have them.

## Bugs of the C#

Kept, as they are what users see:

- Moving an orthographic view with the middle button: `MiddleMousePressed` stays set when no button is held afterwards. The next drag starts with a jump from where the last one ended, and also starts outside the viewport. To fix it, clear `pan_from` in `update` when no button is held.
- The reset key only works while a mouse button is held.
- `WorldToScreen` gives (-100000, -100000) and "in front" for a point beside the image, so a selection box around such points is stretched.
- A ray hits a box behind it, with a negative distance. A ray that starts inside a sphere misses it.
- A key that goes down and up within one frame is lost.
- Adding to a `Transform` gives one with scale 1, and forgets a matrix it was made from. An object's groups count as all 0 if the words that the mask has too are 0.
- Each step of the wheel multiplies a speed by 1.15, without a limit.

Not kept:

- A ray along the side of a box gives NaN: the box is hit from anywhere, or missed although the ray touches it. Here it is a hit if it touches the side. A ray or a box with NaN in it is a miss, for every ray test. A ray without a direction hits a box only from inside.
- A NaN in the wheel, and a colour setting outside 0 to 100%, throw. Here the first is no change, and colours are clamped.
- Framing something with a NaN position loses the camera. Here it does nothing.
- `IsReleased` of an action without a key is true when a key is let go that Veldrid doesn't know.
- Picking can use a projection that is one frame old. `CameraView` is made at use.
- A viewport without a size gives NaN rays. Here it counts as one pixel, and such a ray looks straight ahead.

map-renderer-2.md says that the camera starts at (0, 0.25, -5). It starts at the origin; that is where the reset key puts it.

## Compared with C#

Generator: `parity-app/Generators/RendererMathCamera.cs`. Fixtures: 500 KB in 11 files. All of the table above, and 9 camera sessions of 360 frames through the real `ViewportCamera`, with its whole state after each frame: keys, look, wheel, pan, preset views, slices, mode changes, framing, resizes, changed settings.

- Sums, products and roots are equal bit for bit. What goes through a sine, tangent, arc function, power or exponent has a tolerance, as the C library differs between systems. All tests pass when each such result is changed by its last bit at random, up, down or both (32 runs).
- Not compared: `release_all` and `Ray::transform` (C# has no such functions), viewports without a size, and the differences above. They have tests of their own.
- The fixtures were made on Linux only.

## Check

A second reading of every file, and a throwaway program that ran the same random input through C# and Rust: 4 seeds with 5.3 million compared results each. Each has 60,000 rays, 30,000 pairs of boxes, 6,000 cameras, 40,000 frames of input, and 240 camera sessions of 500 frames with random bindings, settings, commands and blocked keys. Whole numbers, NaN and infinity are part of it.

- Everything was equal bit for bit, except what is listed as not kept.
- Found and fixed: `hit_box` was a hit for a ray or box with NaN. `view * projection` was calculated again for every point and ray. The map tools and the box selection would have had to copy `Unproject`, the ray in the space of an object, the corners of a box and `MaskFor`.
- 101 faults were put into the code, one at a time. The tests missed 31, mostly where numbers meet exactly or are at a limit. The fixtures have such cases now, and what the sessions found only by luck has cases of its own. Of the final 149 faults 12 survive: they change nothing, or only the last bit or an exact tie.
- 50,000 boxes against a frustum take 0.4 ms, 50,000 display group tests 0.7 ms (release build, one core).
- In an optimized build the compiler calculates the tangent of the first `focus_distance` itself. Its last bit differs from C#.
- Left: the jump of the middle button. It is what C# does, so the maintainer decides.
- Not run: tests on Windows or macOS.
