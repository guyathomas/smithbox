# Port: renderer-material-definitions

What a material means to the renderer: which textures it has, how they are tiled, blended and tinted, and what its shader does. Only data and
rules, no GPU.

## Where

Crate `sb-resources`, module `material_definitions`. C#: `Renderer/Materials/` and `MaterialData.LoadShaderTable`.

- MaterialDefinition.cs: one file per subject, each with the recipe of the table, its resolved form and the rule between them: `blend`, `detail`,
  `magma`, `surface`, `water`, `snow` (and the older games' water), `fur`, `metallic` (and emissive masks), `mask_blend`, `slots` (characters),
  `paint`, `laser`, `sampler` (tiling, tints, UV sets). `definition` has the order of the rules, `names` what names say, `values` the expressions.
- MaterialBinding.cs is `binding`, MaterialClock.cs `clock`, MaterialMetaparam.cs `metaparam`. `table` and `loading` are the shipped tables.

## API

- `shader_table(game) -> &'static ShaderTable`: read on the first call (3 to 30 ms), then shared. Empty for a game without tables.
- `MaterialDefinition::from_matbin(name, &Matbin, &table)`, `from_mtd(name, &Mtd, &table)`. Fields have the C# names; parts that don't apply are `None`.
- `route(definition, texture_type, metallic_type, gloss_in_specular) -> TextureRoute`, `choose_metallic`, `has_known_blend`.
- `MaterialClock { fixed_time }` with `time(now, settings, is_game)` and `wind(settings)`; `MaterialFeatures::new(settings, is_game).bits()`.
- `read_texture_groups(&[u8])` for a .metaparam.

Definitions serialize with the C# names (JSON has no NaN: it becomes `null`).

## Not ported

- MaterialRefresh.cs reloads models through the ResourceManager: `renderer-flver-materials`.
- `MaterialBank.ResolveDefinition`: DES materials with a `g_LightingType` of 0 and Bloodborne's `GXFlver_Col` are made unlit after `from_mtd`, and a
  MATBIN wins over an MTD: `visual-material-core`. `renderer-flver-materials` needs the same as soon as it looks materials up by name.
- MaterialShaderInfo: `visual-material-core`. The recipes serialize, so that it can go through their fields.
- The GPU records `MaterialMakeup`, `MaterialCustomize` (with its paint mode) and so on: `renderer-flver-materials`.
- MaterialDefinitionDumper, a tool for developers: nobody.

## Bugs of the C#

- `ResolveBlendRecipe` sets `SourceDetailSecondUv` where a detail mask has UV set 1, but `Finish` fills the UV sets in after it. The bit is never set,
  so such masks are sampled with the first UV set. Kept, see `SOURCE_DETAIL_SECOND_UV`.
- All 78 `ScaleSource` of `NR_ColorAdjust.json` are `COLOR0.w`, and the code only knows ER's `COLOR1.w`. NR's layers go without that scale. Kept.
- `LoadShaderTable` has one `catch` around all files: a damaged one costs every table after it.
- Slot and suffix numbers above 2147483647 throw, for a texture called `snp_Texture2D_99999999999_A` for example.

## Different on purpose

- A damaged table costs only itself, with a warning that names the file. The log is the only place that says it, as in C#.
- Numbers that are too large are no number instead of an exception. So are digits other than 0 to 9 in names.
- No table (`null` in C#) is an empty one. A table is read once per process, not once per project.
- `null` in a table where C# has a plain list or text makes the file unreadable. No shipped file has any.
- `ResolvedSlots::color` has the three components that are used, `Sampler::scale` is 0 0 for an MTD (C#: empty), `ResolvedMakeup` has its layers,
  layout and count instead of the GPU record, and `customize` is an enum.
- The clock is a value that is asked with the time and the settings, and starts with the first question.

## Compared with C#

Generator: `parity-app/Generators/RendererMaterialDefinitions.cs`. Generator and test (`tests/inputs/mod.rs`) make the same materials from the shipped
tables: every shader of every table with every permutation, and 69 names for the rules about names, for all 13 games. Each has four materials: all
values set, some left out, other types and hard values (NaN, infinities, huge), and an MTD. Shaders of `_ChrCustomize` have 40.

- 22,992 definitions of 5,181 shaders and permutations with every public field, floats by their bits, and 698,000 routes with their reasons.
  `<GAME>.txt` has a hash of each definition and one of each shader's routes. 33 definitions, which have every part between them, are whole in
  `full.jsonl`.
- The merged tables of each game, number texts, expressions, the features by setting and mode, the wind (to one step of a float, as each system has
  its own sine), a .metaparam and cut off versions of it.

When a hash differs, get the whole results and run the test with the same folder. It then says which field differs:

    SMITHBOX_FULL_FORMS=/tmp/forms dotnet run --project parity-app -c Release-linux -p:Only=RendererMaterialDefinitions -- RendererMaterialDefinitions
    SMITHBOX_FULL_FORMS=/tmp/forms cargo test -p sb-resources

Not compared: materials of a real game, as none is here; whether a result is NaN or infinite; the running clock (it has a test of its own).

Speed (release build, one thread): 12 to 16 µs per material, so the 5,292 made for ER's tables take 65 to 85 ms, and under 1 µs per route.
