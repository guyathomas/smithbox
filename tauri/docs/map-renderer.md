# Renderer and viewport (1 of 2): how it works, and how to present it in Tauri

Brief for the agents porting `Smithbox.Program/Renderer` (56,248 lines), `Editors/Viewport` (10,117 lines) and
`Smithbox.Data/Assets/Shaders` (11,221 GLSL lines, 65 of them for ImGui). Features, files, names, dead code and the work packages are in
[map-renderer-2.md](map-renderer-2.md).

Paths: `R/` = `src/Smithbox.Program/Renderer/`, `V/` = `src/Smithbox.Program/Editors/Viewport/`,
`Shaders/` = `src/Smithbox.Data/Assets/Shaders/`. The C# comments cite design notes (Rendering.md, Lighting.md, Materials
and Textures.md, FX.md, AMD GPU Crash Plan.md) that are **not in the repository**: the comments are all there is.

## 1. Decision: how frames reach the page

**Recommendation: one native Rust renderer on wgpu that always draws into offscreen textures, with the finished frame
sent to a `<canvas>` (option c). Keep the last step behind a `FramePresenter` trait, so a native surface (option b) can be
added on Windows and macOS if measurements ask for it. Don't render in the page (option a).**

### 1.1 What was checked (December 2026)

| Fact | Source |
|---|---|
| Tauri 3 has two runtimes, chosen when building: `tauri-runtime-wry` (WebView2, WKWebView, WebKitGTK; GTK 3 on Linux) and `tauri-runtime-cef` (Chromium on all three; GTK 4 on Linux) | Tauri 3 alpha.0 release notes |
| The CEF runtime forces X11 on Linux (`--ozone-platform=x11`, `GDK_BACKEND=x11`), so it runs under XWayland on Wayland desktops | `tauri-runtime-cef` alpha.7 source, `src/runtime.rs` |
| The CEF runtime clears the Windows clip styles so translucent webviews blend with what is beneath them in the window | same, `window_builder.rs`, `platform/windows/webview.rs` |
| The CEF runtime has offscreen webviews (`Offscreen`): the page is painted into a buffer or shared GPU texture, and the application composes it and forwards input and IME itself | same, `src/offscreen.rs` |
| wry places child webviews on Linux on X11 only | wry documentation |
| WebKitGTK is built **without** WebGPU: `ENABLE_WEBGPU` is `OFF` in the 2.52 branch and on main | WebKit source, `WebKitFeatures.cmake` |
| WebKit turns WebGPU on by default from macOS 26; older macOS has none. That WKWebView follows it rests on an Apple forum reply | WebGPU implementation status page, forum |
| WebView2 and CEF are Chromium: WebGPU on by default on Windows and macOS; on Linux it depends on driver and flags | general knowledge, not checked |
| wgpu 31.0.1 is current. The features used below exist in `wgpu-types` 31.0.1 with the platforms given | crate source |

### 1.2 The options

**(a) WebGPU or WebGL2 in the page, fed over IPC: no.**
- With the wry runtime Linux has no WebGPU, nor does macOS before 26. WebGL2 is everywhere, but has no compute, storage
  buffers, atomics or indirect draws, which light clusters, fog, picking, skinning and instancing all use here.
- CEF would give Chromium's WebGPU on all three, but core WebGPU still has no texture binding arrays and defaults to 4
  bind groups and 16 sampled textures per stage. This renderer has 8 sets and one 32,768-slot texture table, so batching
  and every material shader would need another design.
- A map is gigabytes of vertices and textures, decompressed in Rust, then copied through IPC into the page's process,
  uploaded again there, and lost whenever the page reloads. Picking, gizmos and tools live in Rust next to the documents.

**(b) A native wgpu surface under or beside the webview: later, optional.**
- Best latency, no copies. On Windows a child HWND or the parent window under a transparent webview works (the CEF runtime
  prepares for it); on macOS a `CAMetalLayer` view under a transparent WKWebView.
- Linux is the problem: with WebKitGTK on Wayland the surface must be a subsurface that GTK neither positions nor stacks for
  you; X11 child windows can't be blended with a webview above them reliably.
- The page must leave a transparent hole of the exact size over each viewport, follow docking, scrolling and scale changes
  without visible lag, and forward clicks. Smithbox has several viewports, docked anywhere, with menus over them.
- With CEF there is a stronger variant: offscreen webview textures composed with the scene in one swapchain. It means owning
  input, IME, cursor and accessibility for the whole application. Not before the port is otherwise done.

**(c) Offscreen frames sent to the page: yes.**
- Works the same with every runtime, window system and number of viewports. Menus, docks and overlays are ordinary DOM.
  Runs headless, so an agent can test it without a screen (wgpu on lavapipe) and compare images.
- Cost: readback plus copy into the page. RGBA8 is 8.3 MB a frame at 1920x1080 (498 MB/s at 60 fps), 3.7 MB at 1280x720,
  33 MB at 4K. It adds one to two frames of latency. **These rates are not measured yet**; `renderer-presenter` does so
  first, on each platform.

### 1.3 How to build (c)

1. **Pull, not push.** The page asks for the next frame (`invoke` answered with `tauri::ipc::Response` raw bytes, or a custom
   protocol URL). One request in flight per viewport is the back-pressure: a slow page gets fewer frames, never a queue.
2. **Draw on demand.** Rust answers only when the image differs: camera, selection, loading, animation, material clock,
   TAA still converging. A still viewport costs nothing. The C# draws every frame; keep a "live preview" switch for animated
   materials (`Viewport_Enable_Material_Animation`).
3. **Reduce while moving.** Full resolution RGBA when still. While the camera moves, scale down, or send YUV 4:2:0 planes
   (2.7 times smaller) converted by a small WebGL2 shader on the canvas.
4. Upload with WebGL2 `texSubImage2D`; fall back to 2D `putImageData` when the context is lost.
5. A frame has a small binary header: viewport id, frame number, size, format, camera matrices (so DOM labels, compass and
   scale bar match the image), pick result, flags.
6. Keep three readback buffers in rotation; never wait for the GPU on the thread serving IPC.
7. Input: pointer and wheel events coalesced per animation frame, sent as one command. Camera and gizmo state stay in Rust.
   Mouse look needs relative movement: Pointer Lock where the webview grants it (WebKit needs the host's permission), else
   pointer capture plus Tauri's cursor grab, hide and set-position, which is what the C# does (hide, then warp back).

**Gate**: at 1080p on a mid-range PC, at least 45 delivered fps while orbiting, and at most 35 ms more latency than the C#
program. If one platform fails after steps 2-3, build `renderer-native-surface` for it. The rest of the renderer is the same.

## 2. The C# pipeline

### 2.1 Frame (`R/Scene/SceneRenderer.cs`, static)

1. Rebuild changed descriptor tables; run all high-priority `BackgroundUploadQueue` tasks.
2. Swap the two low-priority queues, run at least 500 tasks (2 while loading) or until 12 ms have passed; submit.
3. Asynchronous transfers on the transfer queue, tracked with fences.
4. `SuspendSceneDraws = IsLoading()`: the scene isn't drawn during a load session, until uploads and tables settle.
5. Run the render queues in the order they were registered: offscreen ones first, then those on the swapchain.
6. Readbacks, then wait on the fence. 3 frames in flight (`BUFFER_COUNT`). Released resources live 4 more frames
   (`DisposeAfterFramesInFlight`), readbacks 12. wgpu tracks lifetimes itself, so this disappears.

### 2.2 One viewport (`R/Scene/SceneRenderPipeline.cs`)

Queue order: Shadows (up to 4 cascades), RainOcclusion, SnapDepth, scene (HDR, offscreen), overlay (after tone mapping).

The scene pass builds light clusters and volumetric fog, draws opaque meshes, then:
- `CaptureSceneDepth` before the first transparent draw: copies depth, draws DistanceFog and VolumetricFog.
- colour copy before the first ScreenEffect draw (FX distortion, radial blur).

Then `PostProcessChain`: SSAO, SSR, TAA, AutoExposure, LightShaft, Bloom, Glow bloom (skipped when nothing glows),
SurfaceView (debug). Then ToneMap (adds bloom and glow, colour grading LUT), optional FXAA, overlays (gizmos, grids, debug
shapes) with an unjittered copy of the scene constants.

Targets (`SceneTarget.cs`): colour RGBA16F, surface (normal, roughness) RGBA16F, indirect, reflection and glow RG11B10F,
depth D32F. Depth is **reversed-Z** (near 1, far 0, GreaterEqual). TAA jitter is off while picking. Orthographic and oblique
views skip fog, shafts, reflections and camera clip; shadows are then centred on `FocusDepth`.

### 2.3 Resource sets

| Set | Content |
|---|---|
| 0 | `SceneParam` uniform (`R/Structs/SceneParam.cs`), `SceneLighting` storage (entry 0 = the view's light, others per part) |
| 1 | `InstanceData` storage, indexed with `gl_InstanceIndex`; the draw's FirstInstance picks the entry |
| 2 | 2D textures, 32,768 slots, non-uniform indexing |
| 3 | cube textures (500); binding 1: 3D textures (2,048) |
| 4 | materials storage (32 MiB), which also holds irradiance volume, map light, lightmap and light cluster tables |
| 5 | samplers: linear repeat, anisotropic x16 repeat, point clamp |
| 6 | picking result storage |
| 7 | bones storage: 64-byte matrices, also skin data; size from `Viewport_Limit_Buffer_Flver_Bone`, clamped 1024..4194304 |

`TexturePools.glsl` clamps every index. Default 2D textures: 0 grey, 1 flat normal, 2 black, 3 white; cube 0 is grey 0.5;
volume 0 is 0.5 (no light). Material texture indices are 16-bit.

`InstanceData` is 96 bytes: world matrix; material index (top bit = no shadow); bone start; skin reference (0 static, 1 rigid,
top bit = weighted, 0x40000000 = lightmap entry); entity id; lighting set; fade (1 - opacity); tint as two half-float pairs
(collision uses it for the hit filter colour).

### 2.4 Geometry and vertex layouts

`GPUBufferAllocator` packs meshes into buffers of 256 MiB vertices and 128 MiB indices, instances into 64 MiB, grass into a
lazy 64 MiB, using `Memory/FreeListAllocator.cs`. `RunWhenResident` tells a mesh its upload is done.

Layouts (`R/Utils/MeshLayouts.cs`, packed): Minimal (position f32x3, uv i16x2, normal i8x4, colour u8x4); Sky (position,
normal); Standard (+ binormal, bitangent i8x4); UV2, UV3, UV4 (+ i16x2 each); Deform (UV2 + two unorm8x4 + half4); Collision
and Navmesh (24 bytes: position, normal, colour, barycentric u8x4); PositionColor; PositionColorNormal (28 bytes).
UVs are fixed point, 2048 per unit, or 1024 for FLVER versions below 0x2000E (spec constant 51). Meshes are triangle lists or
strips with restart, with 16- or 32-bit indices.

### 2.5 Drawing, sorting, culling

- `R/Scene/Renderable.cs`: renderables are structure-of-arrays (`cPipelines`, `cShadowPipelines`, `cBounds`, `cCulled`,
  `cSceneVis`, `cSelectables`...). There are two sets: opaque (scene) and overlay.
- Culling is on the CPU and linear: each box against the frustum, then `RenderFilter`, then `DrawGroup`. The octree is
  commented out. Animated meshes get larger bounds. Shadow casters are tested per cascade in one pass.
- `RenderKey` (u64) sorts by pipeline and buffer; transparent draws back to front, screen effects after them, overdrawn debug
  shapes last.
- `IndirectDrawEncoder` groups draws by pipeline, sets, index format and buffer into multi-draw indirect calls. At most 1,000
  batches per set; **more are silently dropped**. Don't copy that limit.

### 2.6 Pipelines per mesh (`R/Renderable Proxies/MeshRenderableProxy.cs`)

Main, picking (constant 99), wireframe (made when first shown), shadow (98, no face culling), depth prepass (Game mode and
setting only; not decals, fading or selected meshes), collision depth for Snap to Floor, selection outline (inverted cull).
A selected mesh uses the `_selected` shader, one of a map that isn't in focus `_focus`. Pipelines are made on pool threads; the
mesh keeps its old look until they are ready. Decals have depth bias 1024 and slope bias 2.

### 2.7 Shader variants (`Shaders/FlverShader/FlverShader.json`)

`{"", blend, blendmask, blend_uv3, blendmask_uv3, deform, deform_blend}` x `{"", _selected, _focus}` x `{"", _wire}` plus
`deform_outline`, from one vertex and one fragment file with macros. Spec constants: 0 game id; 1-3 blending of normal,
specular, shininess; 4 layer count; 5 blend by second UV; 6 transparent; 7 blend recipe; 8 detail; 9 magma; 10 surface;
11 blending; 12 metallic; 13 alpha from normal map; 14 customize; 15 vertex colour; 16-17 DSR specular; 50 bone transform by
normal.w; 51 UV scale; 60 deformer; 97 linear output; 98 shadow; 99 picking; 100 inverted clip Y.
Game ids: DES 1, DS1 2, DS1R 3, DS2S 4, DS3 5, BB 6, SDT 7, ER 8, AC6 9, DS2 10, NR 15, DB_NT 16, DB 17.

### 2.8 Material selection

1. `MaterialData` (Material Editor) loads MTD or MATBIN and `Assets/Material Definitions/*.json`.
2. `R/Materials/MaterialDefinition.cs` turns one into a definition: samplers, tiling, blend recipe, details, magma, water,
   fur, snow, metallic, emissive masks, slots, paint, laser.
3. `MaterialBinding.Route` maps a texture type name to a use and layer.
4. `FlverResource.ConfigureMaterialShader` picks variant, layout and spec constants.
5. `R/Structs/Material.cs` writes the GPU record: `Material` (24 u16), shading, effects, then optional blocks (Deform, Blend,
   Detail, DetailStack, Magma, Water, Snow, LayeredHeight, ReflectWater, Customize, CustomizeExtra, Makeup, Paint, Laser).
   Every block is a multiple of 48 bytes, and the byte layout is shared with the shader.

Deformers: None, Vat, Sway, WindBend, WindPivot, VatLoop, Swing, Birds, DirectionalWave, VatFrame, Laser. Surfaces: Standard,
Unlit, Water, Fur, Snow, ReflectWater, Laser. Blending: Opaque, Alpha, Add, Subtract, Multiply.
`MaterialRefresh` rebuilds materials in place after an edit; `MaterialClock` drives scroll, wind and vertex animation.

### 2.9 Picking and selection

- Picking is on the GPU: a click turns it on for both queues; fragments under the cursor write depth and entity id with
  atomics; the result is read a few frames later. The id's top 2 bits name the set (0 scene, 1 overlay), the rest the
  renderable, which leads to a weak `ISelectable`. Depth gives the world position. `ModelEditor_Select_Primitives_Only` picks
  overlays alone.
- Click replaces, Ctrl toggles, Shift adds (`ClickSelection.cs`). No pick for 0.25 s after a gizmo, box or menu action.
- Box selection (`BoxSelection.cs`): from 5 px, by the screen box of the 8 corners, at least 3 in front of the camera.
- Gizmos, grid and tools use CPU raycasts on the shapes (`R/Debug Primitives/DbgPrim.cs`, `R/Scene/BoundingBoxHelper.cs`).

### 2.10 Gizmos (`V/Framework/Gizmos.cs`, `GizmoTargets.cs`)

Translate, rotate, scale; local or world space; origin at the object or the bounding box; axes and planes; constant size on
screen. Ctrl snaps to the visible grid, or to `Viewport_Gizmo_Snap_Rotation_Step` degrees. Everything goes through
`IGizmoTarget { HasTarget, AllowScale, GetTransform, Preview, Commit }`: a preview sets temporary transforms, the release
commits one `ViewportCompoundAction`. Children of a selected parent are skipped. Target priority (`VulkanViewport.cs`): moved
grid, ruler, map EDGE, forbidden region, model EDGE, cutscene camera key, cutscene actor, cutscene placement, animation bone,
Lua target, collision point, light shell, collision subtract box, selection. Replace that list with a registry with priorities.

### 2.11 Textures and streaming

- `ResourceManager` (static, 4 threads) runs `ResourceJob`s per pool. Handles are reference counted and loaded by
  `AccessLevel`. `LoadMemoryBudget` limits bytes in flight; the main thread must never wait on it.
- Commit budget 4 ms a frame, at least 2 per job; geometry buffers flush after 1 s idle; unloading waits until no job runs.
- There is no mip streaming: a texture loads whole with its container. Textures nobody supplied are looked for afterwards by
  name rules (`ResourceFallbacks.cs`), at most 4 rounds.
- `TexturePool` uploads through the low-priority queue. Console textures are deswizzled first (PS3, PS4). Special formats: TPF
  format 108 is linear BC1; 38 in DS1R is sRGB BC7.

### 2.12 Skinning and animation

`FlverShader.vert` (`GetBoneMatrix`): weighted vertices read 8 bytes of bone indices and 4 unorm weights from the bones buffer
at `skinReference + vertex index`; rigid ones use one bone in `normal.w`. So the vertex layout never changes and only animated
instances pay. `R/Animation`: `AnimationPackage` finds ANIBNDs and their skeleton, `HavokAnimationData` samples clips and root
motion, `ModelRig` reads bones, weights and dummies from the FLVER again, `ModelAnimator` blends layers and writes a bone range
per instance (skinning matrix per bone, then model-space matrix per bone).

### 2.13 Lighting

`GparamLighting` holds one view's light from GPARAM: sun, hemisphere, fills, fog, exposure. `SceneLight` gathers BTL lights and
bins them into clusters with a compute pass. Irradiance volumes (AC6, ER, NR), light probes (DS3, BB) and lightmaps (DS3, BB, DES)
give indirect light. `RenderMode` 0 **Editor**: viewport sun and environment map, no tone mapping, no effects; 1 **Game**: all of
the Rendering tool's settings.

## 3. From Vulkan to wgpu

| C# / Vulkan | wgpu 31 |
|---|---|
| bindless tables | `TEXTURE_BINDING_ARRAY` + `SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING` (Vulkan, DX12, Metal); raise `max_binding_array_elements_per_shader_stage` |
| unfilled slots | `PARTIALLY_BOUND_BINDING_ARRAY`, which wgpu 31 has on Vulkan, DX12 and Metal. Where a card lacks it, fill every slot with the default texture |
| table updates | bind groups can't be changed: rebuild at most once a frame, start small and double. Measured with wgpu 31 without a graphics card: a table of 4,096 textures costs 1.5 ms to make and 0.4 to 0.9 ms in every pass that binds it, one of 32,768 costs 17 ms and 6 to 9 ms. So keep tables as small as the map needs, and bind them in few passes. The size counts too, not only the textures: on Vulkan wgpu-hal reserves room for 64 groups as soon as a layout is made, which is 2.1 million descriptors for 32,768 textures, and some drivers allow about 1 million in all pools. On DX12 it writes the whole table for every new group, however few textures there are |
| 8 sets | raise `max_bind_groups`; or merge 5 into 2, and 6 and 7 into 1 |
| 5 colour targets | about 40 bytes per sample, over the default 32: raise the limit; `RG11B10UFLOAT_RENDERABLE` |
| multi-draw indirect with FirstInstance | `INDIRECT_FIRST_INSTANCE`; multi-draw where native, else a loop |
| geometry shaders (wireframe only) | none: `SHADER_BARYCENTRICS` (Vulkan extension, DX12, Metal), else expand without indices for wireframe ([renderer-shaders-basic](formats/renderer-shaders-basic.md)) |
| 64-bit picking id, atomics in fragments | one u32, drawn once more into a small target around the cursor; group 6 is then free and holds the bones ([renderer-scene-pipeline](formats/renderer-scene-pipeline.md)) |
| spec constants | WGSL `override`; naga resolves them when the pipeline is made |
| `#include`, macros | a small preprocessor over WGSL modules; keep names and constants of the GLSL |
| u16 and f16 in storage | unpack from u32, so no extension is needed; keep the C# record bytes |
| BC textures | base size must be a multiple of 4: pad or decode small ones; `TEXTURE_COMPRESSION_BC` is optional (decode when missing) |
| varyings up to location 18 | raise `max_inter_stage_shader_variables` or pack them |
| clip-space Y | wgpu's Y is up and depth 0..1: drop constant 100, check winding once |
| indirect draws | on DX12 a draw whose count is in a buffer ignores `first_instance`, so `Gpu` never offers `MULTI_DRAW_INDIRECT_COUNT` there |

`PASSTHROUGH_SHADERS` could load the checked-in `.spv` files, but on Vulkan only in practice. Write WGSL; translating a `.spv` with
naga is a useful aid, not a result. No OpenGL fallback: a machine without the features gets a message and no viewport (what
`NullViewport` does today), and all other editors work.

## 4. State, undo, saving

- The renderer reads documents and writes **no game files**. Editors own documents, and hand proxies to a `RenderScene`.
  A proxy has a selectable, a world matrix and flags; `RenderableProxy` releases it.
- Undo (`V/Action/`): `ViewportAction { Execute(isRedo), Undo(), TouchedScopes }` on `Editors/Common/UndoStack.cs`.
  `ViewportCompoundAction` undoes its children in forward order; the port undoes the last one first (`undo-order.md`).
  `ViewportActionManager` adds: `EditLockReason` (no edits while maps load), `UndoTo`/`RedoTo`, `RemoveActionsTouching`,
  `CountActionsTouching`, `KeepOnlyActionsTouching(scope)` (scope = map id; an action without scope touches everything),
  `TakeHistory`/`RestoreHistory`, `Version` for dirty checks. Moving a grid is not undoable.
- Settings are in `Configuration.json`, one flat object: the sections `ViewportSettings` and `GraphicsSettings` write their
  `Viewport_*` and `GFX_*` keys at the top level. Vectors are `{X,Y,Z[,W]}`. Colours are mostly 0-255, but
  `Viewport_Wireframe_Line_Color` and `Viewport_Collision_Hit_Filter_Colors` (keys `{game}_{hitFilter}`) are 0-1. Keep unknown keys.
- Grids: keys `MapEditor_Grids`, `ModelEditor_Grids`, `TimeActEditor_Grids`, `GparamEditor_Grids`, `FxEditor_Grids`,
  `LuaEditor_Grids`, `Interface_AnimationEditor_Grids`, each `{Primary, Secondary, Tertiary}` of `{Display, Size, SectionSize, Color,
  Position, Rotation (degrees), FollowCamera, SnapPosition_X/Y/Z, SnapRotation_X/Y/Z, RootAxis}`. `ViewportGridSettingsMigration`
  (`V/Tools/ViewportGridSettings.cs`) reads the older flat `{MapEditor|ModelEditor}_{Type}Grid_*` keys.

### Links to other editors

| Link | Where |
|---|---|
| Viewports are made by the universes of Map, Model, Time Act, GPARAM, FX, Cutscene, Projectile, FaceGen, Animation, Lua, Behavior | `*Universe.cs` |
| Tools take input before the camera, in a fixed order: walker (first person), gizmo, wall paint, collision, light shell, navigation, ruler, create at point, EDGE, forbidden region, model EDGE, model collision, region icons, animation bone, cutscene | `VulkanViewport.cs` |
| Material edits, saved textures and param edits update loaded models in place | `MaterialRefresh.cs`, `TextureRefresh.cs`, `IconManager.NotifySaved` |
| GPARAM Editor edits light the viewport live | `GparamLighting.cs` with the Map Editor's `GparamLightingBank` |
| Editors without a map borrow a map's light | `V/Framework/ViewportEnvironment.cs` |
| MCP tools and render snapshots take images | `V/Framework/ViewportCapture.cs` |

## 5. Differences per game

| Topic | Games |
|---|---|
| Shading family (`RenderProfile.cs`) | Legacy, Phong and HemEnv: DES, DS1. Transitional, GGX with gloss in the specular map: DS1R, DS2, DS2S. Modern: DS3 and later |
| Models | FLVER0: DES. Direct reader without FLVER2 objects: all but DS1, DS1R, NR. SpeedTree vertices: ER, NR |
| Materials | MATBIN and metallic: ER, AC6, NR, DB_NT, DB; MTD elsewhere. Texture paths from MATBIN: DB_NT, DB |
| Opacity from vertex alpha | DS3 |
| Indirect light | irradiance volumes AC6, ER, NR; probes DS3, BB; lightmaps DS3, BB (`gi_env_mAA.tpfbhd`, BTAB) and DES |
| Light source | GPARAM: SDT, DS3, BB, ER, NR, AC6. DrawParam banks: DES, with a LightBank row per part and point lights from events |
| Game mode | DS3 is reduced to BTL lights over Editor light (`MapLightsOnly`), as it doesn't match the game yet |
| Exposure | linear AC6, ER, NR; stops SDT; Yebis DS3, BB |
| Tone mapping | from the GPARAM: clamp, Reinhard, filmic, Yebis filmic; BB has its own curve |
| Grading LUT | ER, AC6, NR `/map/mAA/common/mAA_cgrading.tpf.dcx`; SDT, DS3, BB `/map/mAA/mAA_cgrading.tpf.dcx`; textures `mAA_BB_CGradingNNNN`, 16x256 RGBA8 read as a 16-cube. BB uses only its own area's |
| Fog | volumetric AC6, ER, NR, SDT (density x0.1); distance fog DES |
| SSR, volumetric fog, light shafts, TAA | only SDT, ER, AC6, NR |
| Time of day | AC6, ER, NR; irradiance bakes follow it in ER |
| Bloom | SDT x0.5 |
| Console data | DES PS3 swizzle; BB PS4 swizzle |
| Collision files | loose HKX (DES, DS1), HKXBHD (DS1R, DS3, BB, SDT), DS2 binders, layered `h`, `l`, `f` (ER and later) |
| Navmesh | NVM (DES, DS1, DS1R), none for DS2, Havok for the rest; AC6 also has nav volumes |

`R/Scene/GparamProfile.cs` and `RenderProfile.cs` are the tables to copy; no other place should test the game.

## 6. Hard parts

1. The FLVER fragment shader: 3,624 lines tuned against the games. Port it function by function and compare images.
2. The texture table on wgpu (§3) and Metal's missing partial binding.
3. `FlverResource.cs`: vertex decoding, index sanitising and material building in 6,934 lines, with quirks per game.
4. Thread rules: loading jobs, uploads and the scene must not block each other. Prefer one render thread owning the device and a
   command queue; editors send scene changes, never touch GPU objects.
5. Frame delivery (§1.3), which is new code with an unmeasured cost.
