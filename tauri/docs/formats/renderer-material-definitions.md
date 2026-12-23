# Port: renderer-material-definitions

What a material means to the renderer: which textures it has, how they are tiled, blended and tinted, and what its shader does. Only data and
rules, no GPU.

## Where

Crate `sb-resources`, module `material_definitions`. C#: `Renderer/Materials/`, `MaterialData.LoadShaderTable` and the rules of
`MaterialBank.ResolveDefinition`.

- MaterialDefinition.cs: one file per subject, each with the recipe of the table, its resolved form and the rule between them: `blend`, `detail`,
  `magma`, `surface`, `water`, `snow` (and the older games' water), `fur`, `metallic` (and emissive masks), `mask_blend`, `slots` (characters),
  `paint`, `laser`, `sampler` (tiling, tints, UV sets). `definition` has the order of the rules, `names` what names say, `values` the expressions.
- MaterialBinding.cs is `binding`, MaterialClock.cs `clock`, MaterialMetaparam.cs `metaparam`. `table` and `loading` are the shipped tables.

## API

- `shader_table(game) -> &'static ShaderTable`: read on the first call (3 to 30 ms), then shared. Empty for a game without tables.
- `MaterialDefinition::from_matbin(name, &Matbin, &table)`, `from_mtd(name, &Mtd, &table, game)`. Fields have the C# names; parts that don't
  apply are `None`. Where a game has both files for a name, the MATBIN is the one to use.
- The numbers of `Surface`, `Deformer`, `Blending` and `Customize` and the `SOURCE_` bits are the ones the shaders take: `surface as u32`.
- `route(definition, texture_type, metallic_type, gloss_in_specular) -> TextureRoute`, `choose_metallic`, `has_known_blend`.
- `MaterialClock { fixed_time }` with `time(now, settings, is_game)` and `wind(settings)`; `MaterialFeatures::new(settings, is_game).bits()`.
- `read_texture_groups(&[u8])` for a .metaparam.
- For the Material Editor's MaterialShaderInfo: `shader_name(path)`, `short_param(name)`, `texture_slot(type)` and `ShaderKeys::new(shader,
  static_switch).find(&table.blends)`, which looks a table up as a definition does. The recipes serialize, so that it can go through their fields.

Definitions serialize with the C# names (JSON has no NaN: it becomes `null`).

## Not ported

- MaterialRefresh.cs reloads models through the ResourceManager: `renderer-flver-materials`.
- The rest of MaterialBank (reading the files, looking them up by name) and MaterialShaderInfo: `visual-material-core`.
- The GPU records `MaterialMakeup`, `MaterialCustomize` (with its paint mode) and so on: `renderer-flver-materials`.
- MaterialDefinitionDumper, a tool for developers: nobody. It is the only C# user of MaterialMetaparam, so `read_texture_groups` has no user here.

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
- `null` in a table where C# has a plain list or text makes the file unreadable. So do a member that is given twice in one entry, and the name of an
  enum value in other letters or as a number, which C# all takes. No shipped file has any.
- `ResolvedSlots::color` has the three components that are used, `Sampler::scale` is 0 0 for an MTD (C#: empty), `ResolvedMakeup` has its layers,
  layout and count instead of the GPU record, and `customize` is an enum.
- The clock is a value that is asked with the time and the settings.

## Compared with C#

Generator: `parity-app/Generators/RendererMaterialDefinitions.cs`. Generator and test (`tests/inputs/mod.rs`) make the same materials from the shipped
tables: every shader of every table with every permutation, and 70 names for the rules about names, for all 13 games. Each has four materials: all
values set, some left out, other types and hard values (NaN, infinities, huge), and an MTD. Shaders of `_ChrCustomize` have 40, BB's `GXFlver_Col` 400.

- 23,440 definitions of 5,194 shaders and permutations with every public field, floats by their bits, and 755,000 routes with their reasons.
  `<GAME>.txt` has a hash of each definition and one of each shader's routes. 36 definitions, which have every part between them, are whole in
  `full.jsonl`.
- 2,324 definitions of made-up tables (`made_up.jsonl`), for the rules that no shipped table reaches.
- The merged tables of each game and of made-up files, the numbers the shaders take, number texts, expressions, the features by setting and mode,
  the wind (to one step of a float, as each system has its own sine), a .metaparam and cut off versions of it.

When a hash differs, get the whole results and run the test with the same folder. It then says which field differs:

    SMITHBOX_FULL_FORMS=/tmp/forms dotnet run --project parity-app -c Release-linux -p:Only=RendererMaterialDefinitions -- RendererMaterialDefinitions
    SMITHBOX_FULL_FORMS=/tmp/forms cargo test -p sb-resources

A changed table in `Assets/Material Definitions` changes the hashes too: run the generator again.

Speed (release build, one thread): 7 to 13 µs per material, so the 5,692 made for ER's tables take 60 to 75 ms, and under 1 µs per route.

## Check

A second reading of all C# files beside the Rust found no wrong rule. Found and fixed:

- The DES and Bloodborne rules of `MaterialBank.ResolveDefinition` were left to a crate that the renderer may not use. `from_mtd` has them now.
- What MaterialShaderInfo needs (names, slots, the lookup by permutation) was private.
- `Surface`, `Deformer` and `Blending` didn't say that shaders take their numbers, and nothing compared them.
- 100 deliberate faults, one at a time: the tests missed 24, mostly in rules that no shipped table reaches. With the made-up tables one is left,
  which changes nothing: without its check for an MTD, the mask blend still never finds a MATBIN's UV number. 14 more faults, mostly in the new code,
  are caught.
- This report said that the clock differs from C# in when it starts. It doesn't: C# makes its stopwatch at the first question as well.

How it was compared: a throwaway program made random tables (by the recipes' members, and shipped entries with changes) and random materials for all
games, and gave them to both. 1,196 tables, 358,800 materials, 9.3 million routes, 276,000 names of shaders, as many of textures and as many number
texts, 92,000 .metaparam files. NaN and infinity were told apart. No panic, and no difference but for the numbers and digits named above and names with a
line break or a `ſ` (C# takes it for an S).

Left:

- The two C# bugs that are kept change the picture. Whoever fixes them fixes them on both sides.
- `read_texture_groups` has no user yet.
- Not compared: materials of a real game, as none is here; the running clock in a test that stays (a trial gave the same times).
- Windows and macOS were not tried.
