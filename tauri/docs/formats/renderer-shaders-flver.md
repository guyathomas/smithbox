# The shader of models (renderer-shaders-flver-base and renderer-shaders-flver-surfaces)

`crates/sb-render/src/flver_shaders` draws models with their materials. `mod.rs` lists the entry points and says what is in which file.
The C# is `Assets/Shaders/FlverShader`: `FlverShader.vert`, `.frag`, `.geom`, `Families.glsl` and `Family_*.glsl`. The two packages of the
plan were written together, since most materials need both.

`FlverShader::key` gives the variant for a material. There are 7, as in the C#, and each can be selected, out of focus or a wireframe.
Everything else is decided by constants of the pipeline, by the material's record or by `SceneParams::material_features`.

## Differences from the C#

- **Picking** (`fs_pick`), **passes that only take the depth** (`fs_depth`) and **outlines** (`vs_outline`, `fs_outline`) are entry points and
  not constants. As in the C#, the gaps of a selected, dithered mesh can't be clicked.
- **Textures are read with the slopes of the coordinates**, found once at the start (`uvDx`, `uvDy`). WGSL doesn't allow the short way
  inside of a condition that differs between pixels. The C# does it there and leaves the result to the card.
- **The table of materials holds whole numbers** in the shaders now (`Materials.wgsl`), because records have numbers of all kinds.
- **Lights and light volumes** that can't reach a pixel are left out after reading two rows instead of the whole entry.
- **The wireframe view** has no geometry shader. See [renderer-shaders-basic.md](renderer-shaders-basic.md).
- **A material that multiplies** what is behind it leaves the other four targets undefined in the C#. Here they are defined.
- **Lighting debug view 6** writes the dry material into the comparison targets in UV space.
  [Material snapshots](../packages/visual-model-snapshots.md) describes the capture format and how to run it.

## How it was compared

`parity-app/Generators/RendererShadersFlver.cs` draws two random triangles with the compiled shaders of the C#, for 286 random materials of
18 kinds: plain and layered ones, those of recipes, details, magma, water, snow, fur, laser, character colours, paint, moving vertices and
more, for all games, with random lights, volumes, lightmaps, shadows, rain and fog. `tests/flver_shaders.rs` draws the same, and compares
all five targets.

- 278 pictures differ by at most 0.01 (or 1%, above 1), but for one of 144 pixels.
- 8 may differ by 0.05, and more in 12 pixels. Their materials make much of small differences. When all textures of five of them were
  moved by 1/256 of a texel, which is how finely the software card reads them, the pictures changed as much as that.
- A third of them was also clicked in 6 places, and drawn into a map of shadows. Both found the same pixels.
- `MapSpotCone` of renderer-lighting, how light falls off in a cone, is compared with these.

Shader compilation time varies widely with the driver and the cache. Allow extra time for the first run on software Vulkan.
The model snapshot test `snapshots_and_uv_space_oracle_write_complete_runs_without_changing_the_view` separately checks the
UV-space capture path with a fixture model.

## Not checked

- Nobody else has read it yet, and it has never run on a real graphics card. How fast it is there isn't known.
- No material of a game was drawn. The records were made with the C#'s own structs, but filled at random.
- The lines of triangles that reach past the picture. The software card gets them wrong in the C# and in the port, each in its own way.
- The wireframe view was only compared with `WIREFRAME_CORNERS`, and the other way was only compiled.
