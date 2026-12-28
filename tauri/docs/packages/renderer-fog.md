# Fog

The scene draws distance fog for older games and a logarithmic volume for newer GPARAMs. Both run after the opaque depth copy and before translucent surfaces. Orthographic views omit both effects. The volume uses the camera's projection, the sun cascade atlas and the map light table. The fog density scale follows the game profile. The optional analytical pass continues the integral beyond the last slice. Transparent FLVER materials may sample the same volume.

The FVB proxy in `sb-render::debug_primitives` ray marches a separate oriented box. The shader clips against the opaque depth even with the eye inside the box, integrates the scrolling noise and applies the optional height and colour maps. A second wire box serves as the selection target. Like the C# implementation, this proxy reads the light processing interval and shadowing fields without applying them.

Material comparison captures reserve a copy of the opaque colour target. Surface, indirect and glow are already written only by opaque materials. Reading a frame drawn without the capture setting returns an error.

## Checks

- `cargo test -p sb-render --lib -- scene_pipeline lighting:: debug_primitives:: capture::` checks WGSL and CPU layouts, shadow data, fog material packing and scene definitions.
- `SMITHBOX_REQUIRE_GPU=1 cargo test -p sb-render --lib scene_pipeline::fog::` renders the 40 scenes
  from `parity-app/Generators/RendererFog.cs`. It checks which passes ran and compares every HDR
  channel to the C# output. All 40 scenes must agree with one complete reference run within 1%.
- `cargo test -p sb-render --test scene_pipeline --test viewport_host` uses a Vulkan adapter. Tests cover linear and exponential distance, volume dispatch over an odd extent, extension past the last slice, orthographic and disabled states, an FVB behind and in front of geometry, a camera inside its bounds, and opaque material capture.
- Map Editor integration, including GPARAM lookup and FVB texture loading, belongs to map-lighting.

## Reproducing the fog box pictures

Fog boxes use the fractional part of a sine multiplied by 43758 to vary the first step along each
ray and to generate noise. Rounding in the driver's sine calculation can therefore change the picture.
The original `cases.bin` remains intact. An additional C# run on Mesa 25.0.7 with LLVM 19 supplies
the 19 images with boxes in `boxes-mesa25.bin`. All other images and all input buffers are shared.

To reproduce this file, run the `RendererFog` generator on that software Vulkan driver with
`SMITHBOX_FOG_BOXES=mesa25` and the same CPU math library used to create the inputs (Debian 12
libm on x86-64). This mode checks the JSON and the binary inputs against the original cases before
writing the box pictures. It leaves both original files alone.
