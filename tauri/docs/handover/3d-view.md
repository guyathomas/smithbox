# Handover: the 3D view

For whoever goes on with the crate `sb-render`. The design is in [map-renderer.md](../map-renderer.md), the packages and their order
are in [map-renderer-2.md](../map-renderer-2.md) §9, and how a viewport works is in
[architecture/viewport.md](../architecture/viewport.md).

## Where things stand

| Package | State | Where |
|---|---|---|
| renderer-gpu-core | Written, checked by a second agent, findings fixed | main, `src/gpu_core` |
| renderer-presenter | Written, checked, findings fixed | main, `src/presenter`, `ui/src/lib/viewport/canvas`, `app/examples/frame_speed` |
| renderer-textures | Written, checked, findings fixed | main, `src/textures` |
| renderer-scene-core | Written, checked by one other reader, finding fixed | `src/scene_core`, with a report in [renderer-scene-core.md](../formats/renderer-scene-core.md) |
| renderer-resources | Written, checked by one other reader, findings fixed | `src/resources`, with a report in [renderer-resources.md](../formats/renderer-resources.md) |
| renderer-scene-pipeline | Written, compared with the C#, not read by anyone else yet | `src/scene_pipeline`, with a report in [renderer-scene-pipeline.md](../formats/renderer-scene-pipeline.md) |
| renderer-shaders-basic | Written, compared with the C# picture by picture, not read by anyone else yet | `src/basic_shaders`, with a report in [renderer-shaders-basic.md](../formats/renderer-shaders-basic.md) |
| renderer-flver-geometry | Written, compared with the C# byte by byte, not read by anyone else yet | `src/flver_geometry`, with a report in [renderer-flver-geometry.md](../formats/renderer-flver-geometry.md) |
| renderer-flver-materials | Written, compared with the C#, not read by anyone else yet | `src/flver_materials` and `src/flver_model.rs`, with a report in [renderer-flver-materials.md](../formats/renderer-flver-materials.md) |
| renderer-lighting | Written, compared with the C#, not read by anyone else yet | `src/lighting`, with a report in [renderer-lighting.md](../formats/renderer-lighting.md) |
| renderer-shadows-depth | Written, compared with the C#, not read by anyone else yet | `src/shadows_depth`, with a report in [renderer-shadows-depth.md](../formats/renderer-shadows-depth.md) |
| renderer-post-tonemap | Written, compared with the C# picture by picture, not read by anyone else yet | `src/post_tonemap` and the end of `src/scene_pipeline`, with a report in [renderer-post-tonemap.md](../formats/renderer-post-tonemap.md) |
| renderer-post-screenspace | Written, compared with the C# picture by picture, not read by anyone else yet | `src/post_screenspace`, with a report in [renderer-post-screenspace.md](../formats/renderer-post-screenspace.md) |
| renderer-fog | Written, compared with the C# picture by picture, not read by anyone else yet | `src/fog`, with a report in [renderer-fog.md](../formats/renderer-fog.md) |
| renderer-fx | Written, compared with the C# picture by picture, not read by anyone else yet | `src/particles`, with a report in [renderer-fx.md](../formats/renderer-fx.md) |
| renderer-collision-navmesh | Written, compared with the C# byte for byte, not read by anyone else yet | `src/collision`, and `nav_volume` in sb-hkgeom, with a report in [renderer-collision-navmesh.md](../formats/renderer-collision-navmesh.md) |
| renderer-animation | Written, compared with the C# to the bit, not read by anyone else yet | `src/animation.rs`, with a report in [renderer-animation.md](../formats/renderer-animation.md) |
| renderer-preview-capture | Written, not read by anyone else yet | `src/previews` and `src/viewport_host/capture.rs`, with a report in [renderer-preview-capture.md](../formats/renderer-preview-capture.md) |
| renderer-shaders-flver-base, renderer-shaders-flver-surfaces | Written, compared with the C# picture by picture, not read by anyone else yet | `src/flver_shaders`, with a report in [renderer-shaders-flver.md](../formats/renderer-shaders-flver.md) |
| renderer-mesh-proxies | Written, compared with the C#, not read by anyone else yet | `src/mesh_proxies`, with a report in [renderer-mesh-proxies.md](../formats/renderer-mesh-proxies.md) |
| renderer-debug-primitives | Written, compared with the C#, not read by anyone else yet | `src/debug_primitives`, with a report in [renderer-debug-primitives.md](../formats/renderer-debug-primitives.md) |
| renderer-gizmos-grids | Written, compared with the C#, not read by anyone else yet | `sb-viewport/src/gizmos` and `src/gizmos_grids.rs`, with a report in [renderer-gizmos-grids.md](../formats/renderer-gizmos-grids.md) |
| renderer-viewport-host | Written, tested with a software graphics card, not read by anyone else yet | `src/viewport_host`, with a report in [renderer-viewport-host.md](../formats/renderer-viewport-host.md) |
| renderer-viewport-ui | Written, tested with a software graphics card and in Chromium, not read by anyone else yet | `src/viewport_ui` and `ui/src/lib/viewport/panels`, with a report in [renderer-viewport-ui.md](../formats/renderer-viewport-ui.md) |

Nothing in the program shows a 3D view yet.

## The next steps

1. **The measurement on Windows.** `Smithbox-Frame-Speed` (a download of `tauri.yml`, which is started by hand) turns a scene of 4,000
   objects and writes `Smithbox-Frame-Speed.txt` beside itself. The maintainer runs it and sends that file back. It decides two
   things:
   - At least 45 pictures a second at 1080p while turning, and at most 35 ms more delay than the C#: then the way pictures reach the
     page stays. If not, `renderer-native-surface` is needed on that system. The packages above don't change with it.
   - How large the table of textures may be. 32,768 is what the C# has. If "Tables of textures" shows that a pass costs too
     much, make `TableSizes` smaller.

   "Fast enough" answers the first. "Many textures in one draw" must say right. If not, the card reads the wrong
   texture out of the table, and `TexturePools.wgsl` has to change before any material is written. Compare also how dragging feels in
   both programs, at a display scale of 100% and at another.
2. The rest of §9 of the map. The first editor with a viewport can be written now.

## Never tried

- A real graphics card, DX12 on Windows, and Metal on macOS. Everything was drawn by a card in software (Mesa's lavapipe) on Linux
  with Vulkan's validation layers. The code for the other systems is only type-checked.
- The window of the measuring program. It ran from start to end in Chromium, served with `--serve`.
- Real game files. The order of the sides and levels in PS4 cubes (Bloodborne, Dark Souls 3, Sekiro) rests on what the C# library
  writes, and differs on purpose from the C# renderer, which shows pixels of other sides. A real cube with levels should be looked
  at.

## How it fits together

- `Gpu` opens the card. When a card is lost (`Gpu::lost`), everything does nothing, without a panic, until all of it is made again
  with a new `Gpu`. `viewport_host::Graphics` does it when the next viewport is opened.
- Each open viewport has a thread that draws, and one that sends pictures. A picture is only drawn when something called
  `Viewport::changed` and the page has given a credit. While the camera moves it goes as YUV planes, and 150 ms after it stops as
  exact RGBA. The way there is a WebSocket on 127.0.0.1 with a random port, a token for each start and a check of the page's origin.
  If it can't be opened, pictures go through the command `viewport/picture`.
- A `TextureSlot` is a place in one of three tables (2D, cubes, volumes) that every material shader reads by index. Dropping it frees
  the place at once, so hold the slots of a frame until the frame has taken its groups. Call `TextureTables::update` once in a frame.
- The order in a frame: apply changes, decide what is drawn, update pools and tables, record the draws.

## Traps

- **Cost of a table:** each pass that binds a table of textures takes time for every texture in it (without a real card 0.4 to 0.9 ms
  for 4,096 and 6 to 9 ms for 32,768). Bind it in few passes. Changing a bind group binds all groups above it again.
- **Memory of a table:** on Vulkan wgpu reserves room for 64 groups of a layout at once, which is 2.1 million descriptors for 32,768
  textures. Some drivers may refuse that. On DX12 it writes the whole table for each new group.
- **`Queue::write_texture`** gives up the whole card when there is no memory. `textures/upload.rs` therefore has a buffer of its own.
  wgpu frees it only when the device is polled, so call `Gpu::wait` after a load without a frame.
- **`device.destroy()`** panics if another thread has a buffer mapped. Only tests call it. A lost card tells at once, a destroyed one
  only when it is polled.
- **Validation layers** sometimes crash (SIGSEGV) when a test opens a card while another uses one. `tests/common` and
  `memory_tests::gpu` let only one test have a card at a time. Use them.
- **Tests without a card** leave themselves out, unless `SMITHBOX_REQUIRE_GPU=1` is set. `ci/check.sh` sets it where a Vulkan driver
  is installed.
- **Time of the check:** wgpu and `sb-render` take about 2 minutes of processor time to compile the first time. wgpu's features are
  already the fewest that work, and less optimization saves only 16 seconds.
- **Page tests** of two worktrees meet on the ports 23315 and 1431. `pnpm vitest run --api.port=<number>` helps for the first, and
  `unshare -n` with the loopback interface brought up for both.

## For the maintainer to verify

- On Windows: `Smithbox-Frame-Speed` runs to the end, says "Fast enough: yes" and "Many textures in one draw: right". If not, see step 1.
- On Windows: dragging in that window with the right and the left button feels as in the C# program, also at a display scale other than 100%.
- With real game files, once textures can be seen: the sides of a cube map of Bloodborne, Dark Souls 3 or Sekiro fit together, also in its
  smaller levels.

## Open questions

- PS3 formats 6, 9 and 22 and the textures of the Switch 2 follow the C#. No file was there to look at.
- When the tables are full, a texture keeps the default one and nothing tells the user. Whoever loads should.
- Each package was taken apart by two to four agents that hadn't written it, and that found 36, 32 and 16 faults, some of them grave.
  renderer-scene-core and renderer-resources had one other reader each, and renderer-scene-pipeline,
  renderer-shaders-basic, renderer-flver-geometry, renderer-flver-materials, renderer-lighting, the two renderer-shaders-flver, renderer-mesh-proxies, renderer-debug-primitives,
  renderer-gizmos-grids, renderer-viewport-host and renderer-viewport-ui none.
