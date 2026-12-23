# Port: renderer-locators

Which file each model, texture and collision is in, and the names the renderer finds them by. In `crates/sb-project/src/locators`.

## Ported from `Smithbox.Program/Renderer`

| C# | Rust |
|---|---|
| `Locators/PathBuilder` | `path_builder.rs`: `relative_path`, `asset_map_id` |
| `Locators/ModelLocator` | `models.rs` |
| `Locators/TextureLocator` | `textures.rs` |
| `Locators/TextureNameIndex` | `texture_index.rs`, read by `shipped.rs` |
| `Locators/TextureUpgrades` | `texture_upgrades.rs`, read by `shipped.rs` |
| `Locators/ResourceDescriptor` | `descriptor.rs` |
| `Locators/LocatorUtils`, `Resource Manager/Pool/ResourceName` | `resource_name.rs`. **renderer-resources takes it from here** |

`text.rs` and `ignore_case.rs` do what .NET does with texts: `Substring`, `ToUpperInvariant`, `OrdinalIgnoreCase`.

## API

- `relative_path(&project, "chr/c1000/model") -> Option<VfsPath>`: the file for a virtual path. It need not exist.
- `asset_map_id(&project, map) -> Option<String>`: the map whose folder has the files of a map.
- `models::{map_piece, map_collision, connect_collision, navmesh, character, object, part, placed_object_collision, ...}` and
  `textures::{map_textures, character_textures, ...}` make a `ResourceDescriptor`, which has `name()` and `container(&project)`.
- `textures::DesReferences::new(project).containers(texture_path)`: the files that Demon's Souls models borrow textures from.
- `TextureIndex::of(game)`, `choose_container(&project, name, is_present, was_tried)`, `upgraded_texture(&project, name)`.
- `resource_name::{normalize, file_name, nested_split_data_path, is_tpf}`.

**What C# reads from the editor is an argument here.** Without a collision type, C# takes `CurrentHavokCollisionType` of the settings,
or low when the project has no Map Editor (`Handler.MapEditor` is null), which the Model Editor can meet.
These callers count on it and have to pass it: `MsbEntity.cs:326` and `:427`, `ModelUniverse.cs:343`, `ModelContainer.cs:872`.

## Left out

- `ParamLocator`, and the field `AssetPath` that only it needs: param-assets.
- `TextureLocator.GetFlverTextureVirtualPath` (all that read `SelectedProject`), `ResourceDescriptor.AssetID` and `CompareTo`: nobody uses them.
- The arguments `lowDetail` (nobody passes it) and `binder` (both of its values lead to the same file), and the second id of
  `GetMapModel`, `GetChrModel`, `GetObjModel` and `GetPartsModel` (always the same as the first).
- `IsValid` and `GetNullAsset` (which C# takes for valid): `None`. The debug log about files that aren't there.

## C# bugs, for the maintainers

1. `PathBuilder` looks for the legs of Dark Souls II (`lg_*`) in `/model/parts`: it compares two letters with "leg". The file list of
   each version has 442 files in `/model/parts/leg`. **Corrected here**. The golden file has no such path.
2. `PathBuilder` returns "/" for what a game doesn't have, so checks for null or empty after `GetContainerPath` never apply.
3. `ModelContainer.cs:875` and `:886` check `AssetPath`, which map collision never has, so the Model Editor loads it as a mesh.
4. `MsbEntity.cs:326` doesn't say that a connect collision is one. It follows the chosen layer, but `MapResourceHandler.cs:141` loads the low one.
5. Demon's Souls: one TPF with a name of less than 8 characters in an area's folder makes `GetMapTextureVirtualPaths` fail for the map.
   Such a file is skipped here.
6. Two `ResourceDescriptor` with the same archive and no path of their own aren't equal, so sets of them have copies. Here they are.
7. The references of Demon's Souls are kept for as long as the project, also when files are added.

## Other differences

- `None` stands for "/", for an exception and for what `VfsPath` refuses (`..`, `:`, `*`, control characters).
- Digits of other scripts don't make a map id. Texts are compared letter by letter, not by the rules of a language.
- Demon's Souls: an area is found in any case, `M02` too.
- A collision whose name starts with a drive or two slashes (`c:x`, `\\x`): Windows cuts off more of it. No file list has a name with
  a colon or a backslash.
- An index or upgrade table with any wrong value isn't used at all. In C# a wrong container number fails at the lookup.
- `DesReferences` belongs to whoever loads, for one load, with its own copy of the project: new files are found by the next load.
  It is worth having: finding the files of a map takes 0.27 ms and is asked for each texture of each model, a known one 0.25 µs.
- Rust and .NET disagree on the upper case of some Greek letters with an iota below and of letters newer than .NET's tables.

## Compared

Generator: `parity-app/Generators/RendererLocators.cs`. Tests: `tests/locators.rs`, `src/locators/tests.rs`.

- All 559 lines of `PathBuilder.golden.txt`, and the cases of `PathBuilderTests.cs`. No line of it is an exception; 51 are "/".
- For all 13 games: every function over many ids and maps, with short, empty and non-ASCII ones, and 33,000 random virtual paths.
- Made-up projects with files in the project, in the game, in both or missing: DES, DS1, ER, NR, AC6, DB_NT, DB, BB.
- Every name in the 12 indexes, also in upper case, and in the upgrade table. 180 choices of a container with loaded, queued and tried ones.
- `OrdinalIgnoreCase` for every character below U+20000.

The generator runs on Linux, where `Path.Combine` and `Path.GetFileName` take a backslash for a letter, and files are found only in
their own case. Backslashes have a test with what the C# source gives with .NET's `Path` for Windows, other cases one from its rules.

Loading an index, once per game, takes 25 ms and keeps 3.3 MB for Bloodborne, 22 ms and 4.2 MB for Elden Ring; 10 MB at the peak
(release build, Linux).

**Not compared:** anything with files of a real game, and a run on Windows.

## Check

By a second agent, line by line and with a program of its own (not in the repository).

- **Compared:** 7.3 million calls that aren't in the fixtures, six seeds: every function and game, names with slashes of both kinds,
  drives, control characters, digits and letters of other scripts, cut and empty names, 38 made-up projects for each seed, the
  textures of all 12 indexes, and references with the real file list of Demon's Souls. The C# of the paths was the source in
  `src/` with .NET's `Path` for Windows (written after .NET's source), the rest the built program. All differences are among those
  listed above. Nothing panicked.
- **Faults put in on purpose:** 81. The tests now catch 80. The last one was in code that did nothing, which is gone.

Found and fixed:

- `map_textures` (Demon's Souls) asked for the map's own TPF at a path made by hand. For a name with a slash in front it named a file
  that isn't there.
- An unreachable branch in `map_textures`, and a check for double slashes that `VfsPath` makes anyway.
- Six faults got past the first tests, about: maps beside m29 and m99, an area with a TPF of its own name, other files among an area's
  TPFs, `common_body` in low detail, letters with a special upper case.
- This page didn't say what C# does without a Map Editor, nor the differences for drives and for areas in upper case.

Left: the C# bugs above are for the maintainers, the legs of Dark Souls II among them. The macOS type-check wasn't run.
