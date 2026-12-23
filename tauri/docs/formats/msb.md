# Port: msb

What the agents that wrote it reported: the engine, the field access crate, the table generator and Elden Ring. "Adding a game" at the end is for the other nine formats.

## Crate

- sb-msb (tauri/crates/sb-msb): the engine and a module per game
- sb-fields (tauri/crates/sb-fields): access to the fields of any object by name
- Generator of the tables: parity/MsbTables. It writes `src/<game>/*.rs` from the C# classes and the source of their read and write methods
- Generator of the fixtures: parity/MsbFixtures.cs (any game) and parity/Generators/MsbErFixtures.cs

## Ported

- MSBE: every kind of model, event, region, route and part, the empty layer param, every version of the params, every shape with composite ones, every optional block
- Names: duplicates get ` {2}` when read and lose it when written; blank names; references between index and name; the instance counts of models; entries regrouped by kind when written
- "Ignore asserts", and the list of references to names that don't exist, which stop the file from being written
- The attributes of the C# properties, in the descriptors: MSBReference, MSBParamReference, MSBRegionIDReference, NoRenderGroupInheritence, EldenRingAssetMask and any other
- sb-fields: get, set, insert and remove by path, conversion, text parsing, JSON, walk, diff, snapshot, assign. Descriptors can be static or built at run time

## Not ported

- **Item:** The `IMsb` interfaces and the C# Clone and DeepCopy methods **Reason:** `Msb`, `MsbParam`, `MsbEntry` and `Clone` do the same

## C# bugs

- **Where:** MSBE, Asset.UnkT54PartName **Problem:** Looked up without its owner: a name in other case isn't found, and the message doesn't say which part it is **Handled by:** Found in any case like all other names, with the usual message
- **Where:** References to events, where events can have the same name: patrols in MSBS, MSB3 and MSBB, environments in MSB1 **Problem:** Only the name is kept, so on save the reference goes to the first with that name. If the name is blank, it is lost. MSBB also takes an earlier name in other case **Handled by:** The reference says which one it means: `path {2}` is the second called `path`, ` {1}` the first without a name. The names of the events stay as they are. Not for DS2, whose references take the last. The number is counted again when saving: if an earlier event with that name is added, removed, moved or renamed, the reference means another one, or is missing. Whatever edits events has to change such references too
- **Where:** 64-bit offsets in every game **Problem:** Cut to 32 bits, so a damaged file is read from elsewhere **Handled by:** Reading fails
- **Where:** MSB_NR, GetEntries **Problem:** Leaves out Events.AutoDrawGroups and the regions StaticWaypoints, MapGridLayerConnections, EnemySpawnPoints, SoundStates, MapVisibilityOverrides and OpenCharacterActivateLimits, so saving loses them **Handled by:** The generated tables write them after all other kinds
- **Where:** MSB_DB_NT, GetEntries **Problem:** The same for the regions EnemySpawnPoints, SoundStates and OpenCharacterActivateLimits **Handled by:** The same
- **Where:** MSB_NR and MSB_DB_NT, the lists GetEntries leaves out **Problem:** They are null in a new map **Handled by:** Empty here
- **Where:** MSB_AC6, Event.PatrolRoute **Problem:** A new one writes 64 region names where 24 are read, so what follows them is read from the wrong place **Handled by:** 24, as in the file
- **Where:** MSB_DB_NT, enemies **Problem:** A new one has no SceneGparamData and can't be written **Handled by:** Always there in the generated tables

## Deliberate differences

- What "Handled by" says above
- An entry is one struct with the common fields and an enum with what its kind adds. By name, both look like one C# object
- Entries are in one list per param, in the order of the file, not one list per kind. `of_kind` gives a kind
- Lists with a fixed length are arrays, so they can't have a wrong length
- Values of enums that C# doesn't know are kept where C# keeps them, and refused where it refuses them
- Counts and lists are checked against the size of the file before memory is taken
- A list or index too large for its place in the file stops the file from being written; C# cuts it off
- The regions of a composite shape are found in any case, like other names; C# finds only exact ones

## Api

```rust
// sb_msb
er::MapFile { models, events, regions, routes: Param<_>, layers: EmptyParam, parts: Param<Part> }  // sb_io::SoulsFile, Default, Clone, PartialEq
Param<E> { version: i32, entries: Vec<E> }          // of_kind("Enemy")
er::parts::Part { name, model_name, .., data: PartData }     // PartData::Enemy(Enemy), ..
Shape::{Point, Circle, Sphere, .., Composite { children }}

trait Msb { params, params_mut, param("Parts"), param_mut, missing_references }              // every game
trait MsbParam { version, kinds, describe_kind, len, entry, entry_mut, insert, remove }
trait MsbEntry: sb_fields::Object { kind, name, set_name, shape }
Kind { name: "Enemy", type_name: "SoulsFormats.MSBE+Part+Enemy", list: "Enemies", number }

// sb_fields; paths use the C# names, such as "EntityData.EntityGroupIDs[3]"
get(&object, path) -> Result<Value>          set(&mut object, path, value) -> Result<Value>   // the old value
insert(&mut object, path, index, None)       remove(&mut object, path, index)                 // None is a new item
walk(&object, |path, field, value| ..)       diff(&a, &b, max) -> Vec<Difference>
snapshot(&object) -> ObjectValue             assign(&mut object, &value)     copy_matching(&from, &mut to)
FieldType::parse(text), from_json(json); Value and ObjectValue serialize to JSON
FieldDesc::attribute("MSBReference")?.arg("ReferenceType")
fields! { Type as "C#.Name" { field "Name" [Attribute(Arg = "x")] } }                         // for plain structs
trait Object { object_type, get_at, set_at, node_at, node_at_mut }                            // by hand: params, Havok
```

## Changed existing

- tauri/Cargo.toml, Cargo.lock and README.md: the two crates, by the first agent. No file under src/ was changed

## New dependencies

None in Rust. parity/MsbTables, which only the port uses, takes Microsoft.CodeAnalysis.CSharp from NuGet.

## Tests

- `cargo test -p sb-msb -p sb-fields`. The fixtures are written by the C# library: an empty map, one with two of every kind and a value in every field, one with duplicate, blank and Japanese names, one with other versions, and a new entry of every kind. The tests compare every property and every byte, and put each entry through JSON
- `damage_does_what_it_does_in_csharp` makes 1,200 changes to the maps, a part of them with asserts ignored, and compares the outcome with C#'s: both fail, or both write the same bytes. The only exception is an offset beyond 32 bits
- `survives_damage` makes random changes with a limit on memory
- The engine was also tried on other games, without keeping the output. NR (with event versions 77 and 80), SDT, DS3, DES (big-endian, 32-bit) and DS1 (32-bit) passed the same tests, damage included, with their hooks filled in. For DS2 and AC6 only the generation was tried

## Unverified

- No real game file was tested. That C# keeps every byte of one is only its own claim
- The exception for offsets beyond 32 bits covers any error that names such a number, so another fault with the same message would not be seen
- Only run on Linux x64

## Adding a game

Every game has its own folder, test, fixture generator and doc. Nothing shared has to be edited unless the engine lacks something; `src/lib.rs` already declares the module.

| Game | C# class | Module | Hooks | To know |
|---|---|---|---|---|
| Sekiro | MSBS | `sdt` | 0 | Done: `msb-sdt.md` |
| Dark Souls III | MSB3 | `ds3` | 6 | Done: `msb-ds3.md` |
| Bloodborne | MSBB | `bb` | 4 | Done: `msb-bb.md` |
| Demon's Souls | MSBD | `des` | 1 | Done: `msb-des.md` |
| Dark Souls | MSB1 | `ds1` | 1 | Done: `msb-ds1.md` |
| Dark Souls II | MSB2 | `ds2` | 4 | Done: `msb-ds2.md` |
| Nightreign | MSB_NR | `nr` | 8 | Done: `msb-nr.md` |
| Armored Core VI | MSB_AC6 | `ac6` | 7 | Done: `msb-ac6.md` |
| The Duskbloods | MSB_DB_NT | `db_nt` | 4 | Done: `msb-db_nt.md` |

1. Write the tables, from `tauri/parity/MsbTables`: `dotnet run -c Release-linux -- MSBS ../../crates/sb-msb/src/sdt`. It fills in the empty module. It doesn't overwrite a `mod.rs` or `hooks.rs` that has code. The other files are never edited by hand: change the generator and run it again.
2. Read the report it prints. Each line is something the C# does that needs a look: a property that isn't in the file, a list that saving loses, a reader and writer that differ. "Isn't a param" is a value of the file itself: add it to `mod.rs` with `Format::DEFAULT, also { big_endian: bool = false } => {`, and use it in `set_format`.
3. Fill in `hooks.rs`. A hook is code the generator couldn't turn into steps; the C# is quoted in it, and `todo!()` marks what is missing. "Unless asserts are ignored" means `r.ignore_asserts` skips the check. The quoted `br.AssertInt32` is such a check too, so use `r.assert_i32`: `assert_pattern` always checks. Useful in hooks: `cx.offset("name")`, `cx.start()`, `cx.fill_offset(w, "type_data", there)`, `cx.position_of("name")` and `v.read_section(Section::type_data, r, cx)`.
4. Finish `mod.rs`: the file's header, `set_format` and what is around the params, from the C# `Read` and `Write`.
5. Write `parity/Generators/Msb<Game>Fixtures.cs` like `MsbErFixtures.cs`, and run it from `tauri/parity` with `-p:Only=Msb<Game>Fixtures`. It names the properties it can't fill and the kinds that can't be written; complete those with the `Complete`, `Skip` and `New` options. `CompositeShapes = false` is for games without them, `Unicode = false` for names that aren't UTF-16.
6. Write `tests/<game>.rs` like `tests/er.rs`, with fixtures in `tests/fixtures/<game>`. `check_except` and `check_new` take the properties that are different on purpose. Cover every version the C# has a branch for, and every branch in a hook.
7. Write `docs/formats/msb-<game>.md` in the form of this file.

Things already found:

- Entries begin with the offset of their name, but parts of BB with that of a description. The generator writes `names Utf16 unique offset 1` for it.
- DS1 and DES: `varint_long` is false, and there is no file header, so leave out `read_file_header` and `write_file_header`.
- DS3 has `bone_names: BoneNames` after `parts_poses`. `BoneNames` keeps the names that nothing uses, which C# loses: see `msb-ds3.md`. Fixtures need `SibPath = ""`; null writes no padding.
- DS2 has routes, layers and bone names (`BoneNames::new(.., true)`) that C# doesn't show: params without a C# name in `msb!`. The size of offsets comes from the file. Its fixtures need arrays for lights and a valid collision enum.
- DB_NT doesn't check the last offset. Fixtures need SceneGparamData, and the data of assets and map connections.
- AC6 fixtures need `Complete` for patrol routes, sounds and routes.
- DS1's new generators have empty lists where the file has 4 and 32 items: use `check_except` for SpawnPointIndices, SpawnPartIndices and their names.
- A value that C# reads, forgets and writes as a constant becomes a hidden field, `ignored1` and so on. Its damage test needs `check_damaged_with`, which first takes out what C# loses.
- `at(gparam: gparam_struct or missing)`: the reader accepts that the file lacks a section its kind has. The generator writes it where no hook of the entry has its own rule. The entry keeps that in the hidden field `missing_blocks` and is saved without the section, until there is something in it.
- `unk88_data if unk88_data { some(unk88_data) }`: a section the C# reads but doesn't write. It is kept if the file has it.
- `rest(rest)`: data the C# has no fields for, up to whatever comes next in the file.
- A string block with a smallest size: take `cx.position_of("name")` in a hook and pad the rest.
