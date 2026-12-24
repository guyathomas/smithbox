# The basic shaders (renderer-shaders-basic)

`crates/sb-render/src/basic_shaders` draws what doesn't have materials of its own: map collision, navmeshes and their lines, markers
of the editor, grids, models without textures, and the outline of the selection. `mod.rs` lists the files with the vertices, the
variants and the material that each needs. From C# these were 17 pairs of files in `Assets/Shaders`, often copies of each other. Here
there are 6 shaders, with `SELECTED`, `FOCUS` and `WIREFRAME` as defines.

## Shared files

- `SceneOutput.wgsl`: `DisplayColor` (the constant 97, squares a colour that was chosen by eye when the target holds linear light) and
  the look of a map that is out of focus.
- `Skinning.wgsl`: the bones at group 6 and the constant 50. The FLVER shader needs the same.
- `Wireframe.wgsl`: the lines of the wireframe view, also for the FLVER shader.
- `TriangleEdges.wgsl`: edges of triangles whose vertices say which corner they are.
- `DebugMaterial.wgsl` with the Rust `DebugMaterial`: the material of markers and grids.

## Differences from the C#

- **Picking** is an entry point of its own, `fs_pick`, instead of the constant 99. It leaves out the camera's clip and the hidden parts
  of navigation volumes, but not the gaps of dithered meshes, as in the C#. Markers can be clicked from 4 pixels away.
- **Bones** are read as rows of 4 numbers. The C# has two buffers at one binding, one of matrices and one of weights.
- **The wireframe view** has no geometry shader. The card gives the distances to the edges (`has_triangle_edges`). Where it can't, a
  shader with `WIREFRAME_CORNERS` takes them from the number of the vertex. The mesh then has to be drawn from a copy whose
  triangles share no vertices, with its rows of weights copied as well. Making that copy belongs to renderer-mesh-proxies.
- **Shadows and depth** need no fragment shader: the only thing it did there was the camera's clip, which is 0 in those passes.

## How it was compared

`parity-app/Generators/RendererShadersBasic.cs` draws random triangles with the compiled shaders of the C#, 6 cases for each of the
17: perspective, orthographic and oblique cameras, all kinds of skinning, sliced volumes, tints, dithering and the camera's clip. It also
clicks on 12 places in each case that can be clicked. `tests/basic_shaders.rs` draws the same. No channel of a pixel may be off by
more than 2 of 255, but for 5 of 1,024 pixels at edges, and clicks find the same entity at the same depth.

Both were drawn by the same card in software, which can't tell shaders where the edges of a triangle are. So the wireframe view was
only compared with `WIREFRAME_CORNERS`, and the other way was only compiled.

A click near a marker finds the nearest of the pixels in reach. In the C# it can be any of them, so there only the entity was compared.
