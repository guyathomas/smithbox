# FX renderer

`sb_render::fx` draws particle batches in a viewport. Each batch owns a material and a growable instance buffer. Scene changes coalesce until the drawing thread has a complete frame. When a larger buffer is needed the old draw retains its slot until the replacement is ready. Dropping a batch releases it through the same queue.

Billboards share quad geometry. Their shader handles camera and node orientations, layered and animated textures, trails, soft intersections with opaque geometry, screen distortion, radial blur and reflected lens flares. The screen pass reads a copy of the scene taken after transparency. Flares test the visibility of their source across five depth samples. Model particles draw the UV-bearing submeshes of a FLVER and use the mesh's UV pack scale, culling and opacity. Both kinds use the original effect blend modes.

The editor supplies the particle order, world transforms, texture indices and bounds. Materials remain in a shared table. The renderer writes each table index directly into the instance bytes to preserve all index bits. Effects have no selection pass.

## Checks

- `cargo test -p sb-render --lib fx::` checks the two instance layouts, packed thresholds and material indices.
  On Vulkan it also renders the 105 scenes from `parity-app/Generators/RendererParticles.cs`.
  There are 15 cases per particle type. The comparison checks every HDR channel at the original 1% threshold.
  The flare replay mirrors the C# depth input because that pass samples the opposite half of the image.
  The viewport test below checks occlusion with the normal camera.
- `cargo test -p sb-render --test fx` reads back rendered pixels with a Vulkan adapter. The tests cover a nonzero first instance, coalesced updates, over 64 particles, alpha thresholds, visibility, removal, picking, model depth, scene colour copies, distortion, blur and flare occlusion.
