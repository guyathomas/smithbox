# Shadow maps and depth tools

The scene pipeline draws the sun's cascades into quadrants of one reversed-depth atlas. The cameras use the original projection, including orthographic focus distance. The separate top-down rain map follows wet-weather lighting and stays cached until the caster list changes or the camera leaves the central area.

The map transform tools can submit a snap request with selection bounds, travel direction, excluded objects and surface filters. One private depth projection serves up to 256 groups. The compute pass reduces their covered pixels to one distance per group, and each result is limited to that group's reach. Collision can be a target even when its viewport layer is hidden.

The viewport's Regions menu switches unselected wireframes to bullseyes. A five-tap GPU test can hide icons behind opaque surfaces. When temporal anti-aliasing moves the scene by a fraction of a pixel, the depth lookup follows that shift while screen icons stay in the steady view. It runs for up to 4096 points per frame and does not block the render loop. On failed depth readback, the icons remain pickable. The pointer and canvas use the same DPI scale and order nearby targets first. Selected objects retain their regular wireframes.

## Verification

The scene pipeline tests exercise both depth atlases, hidden collision, exclusions, per-group reach and partially visible icons on Vulkan. Projection tests cover reversed depth, texel snapping, orthographic focus and perspective splits. The map scene test checks the icon page against the loaded map, selection changes and the region visibility filter. The references are ShadowCascades.cs, SnapDepthPass.cs, IconOcclusionPass.cs and RegionIconTool.cs.

Run `cargo test --locked -p sb-render --lib scene_pipeline::depth` to compare the viewport with the C# data from `parity-app/Generators/RendererShadowsDepth.cs`. The 120 shadow cases check each active cascade, the fade and bias values, and the atlas size. The 20 rain cases check the snapped camera centre and lookup. The 80 snap cases check projection, the packed GPU rectangles, depth limits and conversion back to world coordinates. The shader layout test checks the offsets and stride of each `SnapGroup` against the compiled WGSL.

Run `SMITHBOX_REQUIRE_GPU=1 cargo test --locked -p sb-render --test shadows_depth` to draw a floor with a partial roof. The tests read the sun and rain depth maps, move the roof and camera separately, snap against visible and hidden surfaces, and test icon occlusion and the readback limit. Perspective and orthographic cases check icon visibility under temporal jitter. The GPU is required with this setting, including on hosts using Vulkan software rendering.
