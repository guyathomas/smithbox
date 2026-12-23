# renderer-textures

Module `textures` of `crates/sb-render`: textures of the games on the graphics card. The C# is `Renderer/Scene/TexturePool.cs`,
`Renderer/Resource Types/TextureResource.cs` and `Renderer/Utils/DDSDeswizzler.cs`.

- `TextureData::from_tpf` reads a texture of a TPF without a card: PC, PS3, PS4 and Switch 2.
- `upload` makes the texture and sends its pixels, on any thread.
- `TextureTables` has the three tables that shaders read by index (`TexturePools.wgsl`), `TextureSlot` is a place in one.
- `TextureResource::load` does all of it.

## Different from the C#

- **Cubes with levels.** On every platform the C# copies the six sides at once, so with several levels only the first side is right. Here all
  are.
- **PS4 cubes with levels.** The C# renderer also takes all levels of a side to come first and shows pixels of other sides.
  `Headerizer.cs` of the C# library, which also writes such files, puts a level of all sides first. That is what is done here. No real
  file was there to look at.
- PS4 formats 24, 33, 38, 105, 112 and 113 are read. The C# gives an error or random pixels for most of them.
- A PS4 volume isn't shown. The C# puts its first slice in the table of volumes, which can't hold it.
- Of a texture that isn't in whole blocks only the levels that fit are shown.
- Bind groups can't be changed in wgpu, so `TextureTables::update` makes new ones. Frames that are still being drawn keep the old one with its
  textures, so there is nothing like the retired textures of the C#.

## Not verified

- Real game files, real cards, DX12 and Metal.
- Cards without BC compression, without compressed volumes, or without partly bound tables are only pretended in tests.
- PS3 formats 6, 9 and 22 and the Switch 2 follow the C#.

Fixtures: `parity-app/Generators/RendererTextures.cs`. It leaves out what the C# reads from memory it never wrote, since that changes with
each run.
