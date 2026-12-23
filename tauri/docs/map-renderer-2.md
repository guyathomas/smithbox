# Renderer and viewport (2 of 2): features, files, packages

Read [map-renderer.md](map-renderer.md) first: the decision, the pipeline, state and differences per game.
`R/` = `src/Smithbox.Program/Renderer/`, `V/` = `src/Smithbox.Program/Editors/Viewport/`, `Shaders/` = `src/Smithbox.Data/Assets/Shaders/`.

## 7. Features the user sees

### 7.1 Viewport window

| Feature | File |
|---|---|
| Viewport image, input order, click picking, drop position, hidden viewports skip drawing, several per editor | `V/VulkanViewport.cs` |
| Top bar: Editor/Game mode button, cog menu, controls hint; menus Overlay, Gizmo, Rendering, Settings; quick view, placement orb, compass, dummy and node size, label scale, live preview | `V/GUI/ViewportMenu.cs` |
| Overlay text: controls, slice, scale bar, active map, snap increments, dummy and node labels, profiling | `V/GUI/ViewportOverlay.cs` |
| Load panel at the bottom: progress per kind of resource | `R/GUI/ResourceLoadWindow.cs`, `R/Resource Manager/ResourceLoadTracker.cs` |
| Resource list with listeners and mesh providers (developer) | `R/GUI/{ResourceListWindow,ListenerTab,MeshProviderTab}.cs`, `R/Resource Manager/MeshProviderInspector.cs` |
| Filters by type and six saved presets (`Viewport_Filter_Preset_1..6`: Map, Collision, Collision & Navmesh, Lighting (Map), Lighting (Collision), All) | `R/Utils/RenderFilter.cs`, `ViewportSettings.cs` |

### 7.2 Camera (`V/Framework/ViewportCamera.cs`, tool `V/Tools/ViewportCameraTool.cs`)

- Perspective, orthographic, oblique (Cabinet, Cavalier, Plan presets). `Viewport_Cycle_View_Mode`.
- Right drag looks; `MoveForward/Backward/Left/Right/Up/Down` move; Shift fast, Ctrl slow; wheel changes the speed by 1.15.
- Orthographic: wheel zooms by 1.15 to the cursor, forward and backward zoom, middle drag pans.
- Views: `Viewport_View_{Top,Bottom,Front,Back,Right,Left}` (keypad 7, Alt+7, 1, Alt+1, 3, Alt+3), `Viewport_Snap_View_To_Axis`
  (keypad 9), `Reset`; optional switch to orthographic.
- Slice (`Viewport_Toggle_Slice`): Alt+wheel thickness, Alt+Shift+wheel moves the focus.
- Frame a box or position, camera shake, FOV override (cutscenes), camera clip sphere, near and far clip.
- Starts at the origin, and a reset puts it at (0, 0.25, -5); left-handed view.

### 7.3 Selecting, gizmos, grids

| Feature | File |
|---|---|
| Selection list, focus, add, remove, events | `V/Framework/ViewportSelection.cs` |
| Click with Ctrl and Shift; cooldown | `V/Framework/ClickSelection.cs` |
| Box selection; Shift or Alt keep the selection; type switches `Viewport_Enable_Box_Selection_{MapPiece,Asset,Enemy,Player,Collision,Region,Light}`; overlay-only in Model and Time Act Editors | `V/Framework/BoxSelection.cs` |
| Move, rotate, scale handles; `Cycle_Gizmo_{Translation,Rotation,Scale,Space,Origin}_Mode` | `V/Framework/{Gizmos,GizmoState,GizmoTargets}.cs` |
| Up to three grids per editor: size, section, colour, position, rotation, follow the camera, snap to the selection; move with the gizmo | `V/Tools/ViewportGrid*.cs`, `Shaders/ViewportGrid.*` |
| Snap to Floor depth | `R/Scene/SnapDepthPass.cs` |
| Wireframe view: width, colour, opacity, lines only | `Shaders/Wireframe.glsl` |
| Selection outline and tint | `MeshRenderableProxy.cs`, `SimpleFlver_Outline.*` |

### 7.4 Rendering tool (`V/Tools/ViewportRenderingTool.cs`)

Sections, each depending on the editor and game: BTL lights (radius, distance, intensity, cluster count); map lighting (GPARAM file,
hour, weather and outdoor overlays, exposure, background, from collision, hemisphere, model lights, lightmaps, status); DrawParam
lighting (DES: LightBank, ToneMapBank, ShadowBank, ToneCorrectBank, FogBank rows, most used, from part, per part, env lighting, point
lights); global illumination (bake, blend with a second bake, follow time, load all bakes, intensity, auto exposure, normalised
reflections); environment for editors without a map; scene lighting (sun, camera light); shadows (resolution, strength, bias, MSB
flags); tone map; post effects (auto exposure, bloom, glow, FXAA, TAA, fog, fog shadows, local lights and transparents, light shafts,
SSAO, SSR, colour grading, wetness and rain mask); materials (a switch per feature, wind strength and direction, grass density);
debug views (lighting 0-3; surface views Normals, Roughness, Specular, Indirect, AO, Reflection, ScreenReflections, Glow) and tables
of the resolved values. All settings are `Viewport_*` fields in `Application/Settings/ViewportSettings.cs`; texts are
`LOC.Get("VIEWPORT_...")` keys: reuse them.

### 7.5 Drawn content

| Content | File |
|---|---|
| FLVER models, model masks, LOD face sets, material animation | `R/Resource Types/FlverResource.cs`, `MeshRenderableProxy.cs` |
| Collision coloured by hit filter, with opacity; low, high, fall protection, connect collisions | `R/Providers/Collision*.cs`, `R/Resource Types/HavokCollisionResource.cs` |
| Navmesh faces by face data, gates, cost graph; AC6 nav volumes with a height cut | `HavokNavmeshResource.cs`, `NVMNavmeshResource.cs`, `NavVolumeSlice.cs` |
| Regions, lights, dummies, bones, walls, fog boxes, model markers as wire or solid shapes | `R/Debug Primitives/`, `DebugPrimitiveRenderableProxy.cs`, `SkeletonBoneRenderableProxy.cs` |
| Fog volumes (FVB) | `FogVolumeRenderableProxy.cs`, `Shaders/FogVolume.*` |
| FX particles (billboards, models) | `R/FX/` |
| Animation playback, dummies and nodes following it | `R/Animation/` |
| Model and mesh thumbnails in browsers | `R/Model Preview/` |
| Item and menu icons beside param fields | `R/Texture Manager/IconManager.cs` |
| Images for MCP tools and render snapshots (default 768x512) | `V/Framework/ViewportCapture.cs`, `R/Scene/ViewportSnapshot.cs` |

## 8. Files, formats and names to keep

| What | Rule |
|---|---|
| `Assets/Material Definitions/{game}.json`, `{game}_{TextureGroups,TextureInputs,Blends,Details,DetailStacks,Magma,Water,Fur,FurMasks,Metallic,UvSets,Overlays,ColorAdjust,EmissiveMasks,GeneratedBlends,ChrCustomize,Paint,Laser}.json` | Shipped; read by `MaterialShaderTable` (in `MaterialDefinition.cs`) through `MaterialData.cs`. Not every game has every file: ER, NR, AC6 most; SDT Blends and TextureGroups; DS3 Fur and ChrCustomize; BB, DES, DS1, DS1R ChrCustomize; DB_NT TextureGroups |
| `Assets/Texture Indexes/{GAME}.json` | `{Version: 1, Containers: [{Path, Rank}], Textures: {name: [container index]}}`, names compared without case |
| `Assets/Texture Upgrades/BB.json` | `{Version: 1, Upgrades: {name: {To, From}}}`; not used when the project has its own `From` file |
| `Assets/Snapshots/{GAME}.json` | `{Game, Width, Height, Yaw, Pitch, Fov, Time, Models: [{Container, Model, Shows}]}` |
| `Assets/MSB/compass.dds` | Loaded as an in-memory TPF |
| `Assets/PARAM/{game}/Icon Layouts/*.layout`, project copy in `{project}/.smithbox/Assets/PARAM/{game}/Icon Layouts` | Project files first; atlas found by `imagePath` |
| Resource names (`Pool/ResourceName.cs`) | File name without `.dcx .flver .flv .hkx .nvm .tpf .dds .tga .tif .tiff .png .bmp .jpg` (repeatedly), lower case |
| Split binder in a binder | `chr/c1202.chrbnd.dcx` holding `c1202.chrtpfbhd` has its data in `chr/c1202.chrtpfbdt` |
| `Configuration.json` | §4; written by the C# too, so never change types or drop keys |

**Virtual paths** (`R/Locators`): `map/{map}/model/{container}/{model}.flver`, `map/{map}/{hit|connect}/{hi|lo|fa}/...`, `map/{map}/nav`,
`map/{map}/navvol`, `map/{map}/envmap/{file}`, `map/tex/{map}/{0000..0003|env|tex|own|gienv}`, `chr/{id}/model/{id}.flver`,
`chr/{id}/tex[/low]`, `obj/{id}/{model|tex|collision}`, `parts/{id}/{model|tex}`, `aet/{id}/tex`, `aat/{id}/tex`, `systex/tex`,
`sfx/tex`, `menu/tex`, `other/tex`, `loose/...`. `PathBuilder.GetRelativePath` turns each into a file per game; every case is in
`src/Smithbox.Tests/Golden/PathBuilder.golden.txt`. Port that file as the test. `DES` prefers `.dcx` twins.

`TextureNameIndex` is the last of the missing-texture rules, after the container named by the path, AET and AAT rules, shared bodies
and the DES references.

## 9. Not to be ported

| Code | Why |
|---|---|
| `R/Context/{OpenGLCompatGraphicsContext,OpenGLImGuiRenderer,VulkanImGuiRenderer,IImguiRenderer}.cs`, `Shaders/imgui.*`, `R/Texture Manager/{OpenGLTextureHandle,VulkanTextureHandle}.cs` | Draw ImGui |
| `R/Context/WindowPlacement.cs` | Rule only: ignore a saved position off every display or from a minimised window. Belongs to core-app-host |
| `V/NullViewport.cs` | A "no GPU" message in the page replaces it |
| `R/BbTextureDiag.cs` | Marked TEMPORARY |
| `RenderScene.CastRay`, octree code and `RayCastFilter`, `OctreeCullTime`, `CPUDrawTime`, `RenderObjectCount`, `GizmosOrigin.Parent` | Unused or always 0 |
| `src/Veldrid` (28,003 lines), Vortice, SDL | wgpu and Tauri. Only frustum, box and ray maths from Veldrid.Utilities is needed, in `renderer-math-camera` |
| `*.spv`, `compile.ps1`, `FlverShader.json` | Replaced by the WGSL build; the JSON is the list of variants |
| `FlverShader.geom`, `SimpleFlver.geom` | Barycentrics instead |
| Descriptor pools, fences, transfer queue, `DisposeAfterFramesInFlight`, clip Y switch | wgpu's work |

## 10. Work packages

Contents, notes and checks of each package are here. Where dependencies, order or crates differ, `packages.tsv` and
`architecture.md` §14 are right.

Suggested crates: `sb-viewport` (camera, selection, gizmos, undo: no GPU), `sb-resources` (locators, pools, jobs, materials),
`sb-render` (GPU). One module folder per package, so agents don't meet in one file. `renderer-scene-pipeline` defines the pass trait and
**all** fields of `SceneParam`, `SceneLighting`, `Material` headers and bind group layouts at the start, with empty passes; later
packages only fill in their own.

Owned elsewhere, though the files are in `R/`: `Locators/ParamLocator.cs` (param-assets), `Texture Manager/Shoebox/` (1,575,
visual-texture-layout). `MaterialData.cs` is visual-material-core's, the
lighting banks are map-lighting's, `CollisionGeometry` and `NavMeshEdit` are havok-geometry-read's. Two sets of files are claimed twice; proposal
for the maintainers: `Locators/PathBuilder.cs` is this area's (map-core gives way); `R/FX/` with its shaders is `renderer-fx`, and
visual-fx-viewport uses it instead of porting it.

`L` = C# lines (GLSL in brackets). `H/M/E` difficulty.

| Package | Files | L | Depends on | |
|---|---|---|---|---|
| `renderer-math-camera` | `Scene/{Transform,BoundingBoxHelper,ColorHelper}`, `Utils/{EulerUtils,StudioMath,MathUtils,DrawGroup,RenderFilter,ModelMarkerType,RefCount,ResourceType}`, `V/Utils`, `V/Framework/ViewportCamera`, `V/Enums`, Veldrid.Utilities maths | 2,693 | core-settings | M core |
| `renderer-undo-selection` | `V/Action/*`, `V/Framework/{ViewportSelection,ClickSelection,BoxSelection}` | 1,121 | renderer-math-camera, core-save-undo | M core |
| `renderer-gpu-core` | `Scene/{GPUBufferAllocator,StaticResourceCache,SamplerSet,ShaderHelper,FullScreenQuad,ComputePass}`, `Structs/{ShaderSetCacheKey,QuadParam}`, `Utils/ColorSpaceHandling`, `Memory/FreeListAllocator` (280), WGSL preprocessor, headless test harness | 2,264 | none | H core |
| `renderer-presenter` | `Context/{VulkanGraphicsContext,IGraphicsContext}` and new code: §1.3, canvas component, input, measurements | 198 | renderer-gpu-core (start in a bare Tauri window) | H core |
| `renderer-scene-core` | `Scene/{SceneRenderer,RenderScene,Renderable,IDrawable}`, `Structs/{RenderKey,InstanceData,PickingResult}` | 2,644 | renderer-gpu-core, renderer-math-camera | H core |
| `renderer-scene-pipeline` | `Scene/{SceneRenderPipeline,SceneTarget,SceneDepth,SceneColor,RenderMode,RenderProfile*,PostProcessChain}`, `Structs/{SceneParam,SceneLighting}`, `RenderSettings` | 2,282 | renderer-scene-core, core-settings | H core |
| `renderer-textures` | `Scene/TexturePool`, `Resource Types/TextureResource`, `Utils/DDSDeswizzler` | 2,332 | renderer-gpu-core, sb-assets | H core |
| `renderer-locators` | `Locators/*` but ParamLocator | 1,836 | core-vfs, core-project-model | M core |
| `renderer-resources` | `Resource Manager/*` but MeshProviderInspector, `Resource Types/IResource` | 3,679 | renderer-locators, renderer-textures, sb-containers | H core |
| `renderer-material-definitions` | `Materials/*` | 3,819 | sb-assets, core-project-model | H core |
| `renderer-flver-materials` | `Structs/Material`, `FlverResource` 233-2155 and 5283-6519 | 4,068 | renderer-material-definitions, renderer-resources | H core |
| `renderer-flver-geometry` | `FlverResource` 1-232, 2156-5282, 6520-6934, `Utils/MeshLayouts` | 4,123 | sb-assets, renderer-resources | H core |
| `renderer-shaders-basic` | `Collision*`, `NavSolid*`, `NavWire*`, `SimpleFlver*`, `DebugWire*`, `ViewportGrid*`, shared `.glsl` | (2,699) | renderer-scene-pipeline | M core |
| `renderer-shaders-flver-base` | `FlverShader.vert`, `Families`, `Family_*`; of `.frag`: picking, layers, normals, recipe weights, lights, volumes, probes, families, shadows, fog, `WritePixel` | (2,900) | renderer-shaders-basic, renderer-flver-materials, renderer-flver-geometry | H core |
| `renderer-shaders-flver-surfaces` | rest of `.frag`: customize, makeup, skin relief, paint, detail stacks, magma, water, reflecting water, fur, snow, wetness, laser | (1,750) | renderer-shaders-flver-base | H common |
| `renderer-mesh-proxies` | `Renderable Proxies/{RenderableProxy,MeshRenderableProxy}`, `Scene/IMeshProviderEventListener`, `Providers/{MeshProvider,MeshProviderCache,CompositeMeshProvider,RawMeshProvider,Flver*}` | 3,014 | renderer-scene-pipeline, renderer-shaders-basic, renderer-flver-geometry, renderer-flver-materials | H core |
| `renderer-collision-navmesh` | `Providers/{Collision*,Havok*,Navmesh*,NavVolumeSlice}`, `Resource Types/{Havok*,NVM*}` | 2,016 | renderer-mesh-proxies, sb-havok, havok-geometry-read, map-fmt-nav (NVM) | M common |
| `renderer-debug-primitives` | `Debug Primitives/*` but `*Gizmo*`, `{DebugPrimitive,SkeletonBone}RenderableProxy`, `Scene/RenderableHelper`, `Structs/DbgMaterial` | 5,170 | renderer-scene-pipeline, renderer-shaders-basic, renderer-mesh-proxies (base proxy) | M core |
| `renderer-gizmos-grids` | `V/Framework/{Gizmos,GizmoState,GizmoTargets}`, `Debug Primitives/*Gizmo*`, `V/Tools/ViewportGrid*` | 2,640 | renderer-debug-primitives, renderer-undo-selection | M core |
| `renderer-lighting` | `Scene/{GparamLighting,GparamProfile,SceneLight,SceneLightTable,LightClusterPass,IrradianceVolumeTable,LightmapTable}`, `Structs/IrradianceVolumeData`, `LightClusters.comp` | 1,311 (185) | renderer-scene-pipeline, renderer-textures | M common |
| `renderer-shadows-depth` | `Scene/{ShadowCascades,RainOcclusion,SnapDepthPass,IconOcclusionPass}`, `SnapDepth.comp`, `IconOcclusion.comp` | 1,489 (112) | renderer-mesh-proxies, renderer-lighting | H common |
| `renderer-post-tonemap` | `Scene/{AutoExposurePass,BloomPass,ToneMapPass,ColorGradingLuts,FxaaPass,SurfaceViewPass,GparamPostEffects}` and shaders | 1,799 (618) | renderer-lighting | M common |
| `renderer-post-screenspace` | `Scene/{SsaoPass,SsrPass,TaaPass,LightShaftPass}` and shaders | 1,342 (1,061) | renderer-shadows-depth, renderer-post-tonemap | H common |
| `renderer-fog` | `Scene/{VolumetricFogPass,DistanceFogPass,FogVolumeSettings}`, `FogVolumeRenderableProxy`, `Structs/FogVolumeMaterial`, shaders | 1,058 (893) | renderer-shadows-depth | H common |
| `renderer-animation-data` | `Animation/{HavokAnimationData,AnimationPackage,SibcamData}`: skeletons, clips, root motion, finding ANIBNDs. No GPU, so it can start early; havok-anim-clip needs its clip type | 1,318 | sb-havok, havok-anim-codec, renderer-locators | M core |
| `renderer-animation` | `Animation/{ModelAnimator,ModelRig}` | 1,258 | renderer-animation-data, renderer-mesh-proxies, renderer-shaders-flver-base | H core |
| `renderer-fx` | `FX/*`, `FxBillboard.*`, `FxModel.*` | 870 (843) | renderer-debug-primitives, renderer-mesh-proxies | M common |
| `renderer-icons` | `Texture Manager/{IconManager,CachedTexture,TextureManager,ITextureHandle,TextureRefresh}` | 812 | renderer-resources, visual-texture-codec, visual-texture-layout, param-assets | M common |
| `renderer-preview-capture` | `Model Preview/*`, `Scene/{ViewportSnapshot,MaterialOracleCapture}`, `V/Framework/ViewportCapture` | 2,189 | renderer-mesh-proxies, renderer-viewport-host | M common |
| `renderer-viewport-host` | `V/{VulkanViewport,IViewport}`, `V/Framework/IViewportWalker` | 1,504 | core-app-host, renderer-presenter, renderer-mesh-proxies, renderer-gizmos-grids | H core |
| `renderer-viewport-ui` | `V/GUI/*`, `V/Tools/ViewportCameraTool`, `R/GUI/*`, `MeshProviderInspector` | 1,690 | renderer-viewport-host, core-ui-kit | M core |
| `renderer-rendering-tool` | `V/Tools/ViewportRenderingTool`, `V/Framework/ViewportEnvironment` | 2,321 | renderer-viewport-ui, renderer-lighting, renderer-post-screenspace, renderer-fog, map-lighting | M common |
| `renderer-native-surface` | new code, option b, only if the gate in §1.3 fails | 0 | renderer-viewport-host | H niche |

**Order.** gpu-core → presenter (measure first) and scene-core → pipeline, with textures, locators, material-definitions and math in
parallel → resources → flver geometry and materials → basic shaders → mesh proxies → host. First visible goal: one FLVER in Model
Editor with textures, camera and picking, without the lighting, shadow, fog and effect packages.

### 10.1 Notes and how to prove each

- **math-camera**: C# generator writes JSON of matrices, Euler conversions, frustum tests, camera moves; compare to 1e-5.
- **undo-selection**: port `UndoStackTests`; a unit test that a compound undoes the last action first (`undo-order.md`).
- **gpu-core**: headless tests on lavapipe. Allocator tested against a C# trace of allocate and free.
- **presenter**: the only package whose result is numbers. Report per platform: fps, latency, CPU, at 720p, 1080p, 1440p.
- **scene-core, pipeline**: sort keys, instance bytes, draw grouping and culled sets as fixtures; `SceneParam` byte layout against C#.
- **textures**: deswizzled bytes against C#; `ShaderTexturePoolTests` rules (sizes match, every read clamped) as a Rust test.
- **locators**: `PathBuilder.golden.txt`, all lines equal.
- **resources**: `ResourceName` table; fake VFS load with order, budget and missing-texture rounds. Never block the render thread.
- **material-definitions**: C# dumps resolved definitions as JSON for synthetic MTD and MATBIN per game and every shipped table.
- **flver-materials**: the bytes of the material record per definition, from the same fixtures.
- **flver-geometry**: vertex and index bytes for synthetic FLVERs per game, layout and version. The two C# paths (FLVER2 object and direct
  reader) can become one, if both fixtures pass.
- **shaders**: every variant compiles in naga; snapshots of `Assets/Snapshots/*.json` models from the C# program compared with tolerance.
  Needs game files: a maintainer runs both. `MaterialOracleCapture` gives material values without lighting, the best comparison.
- **lighting, post, fog, shadows**: constants computed on the CPU (cascade matrices, cluster ranges, exposure, bloom weights) as JSON;
  images by snapshot.
- **collision-navmesh**: triangle lists from synthetic files against C#.
- **animation, animation-data**: sampled matrices and skin bytes against C# for one clip per SDK; layer blending weights.
- **gizmos-grids**: transforms after a scripted drag; grid migration JSON in and out.
- **viewport-host**: input priority with fake tools; page tests with a mock frame source.
- **ui packages**: manual, with the C# program beside; settings round trip in `Configuration.json`.

## 11. Coverage

Every `.cs` file of `R/` and `V/` is in exactly one row of §9, §10 or the "owned elsewhere" list (checked by script: 66,365 lines, none
missing, none twice). Shaders: 11,221 lines, all in §9 or §10; `FullScreenQuad.*` goes with gpu-core.
