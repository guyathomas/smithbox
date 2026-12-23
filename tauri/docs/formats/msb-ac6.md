# Port: msb, Armored Core VI

The engine and the rules for every game are in `msb.md`. This covers the module `ac6` of sb-msb, the C# class `MSB_AC6`.

## Crate

- sb-msb, module `ac6` (tauri/crates/sb-msb/src/ac6), with its hooks in `hooks.rs`
- Generator of the fixtures: parity/Generators/MsbAc6Fixtures.cs

## Ported

- Every kind of model, event, region, route, layer and part
- What depends on the version of the params, 52 and later or before: the end of assets, the number of an EnvMapPoint, and the padding of garage cameras
- Regions with and without data of their kind, and the bytes of regions of type Other
- Enemies without the first of their two structs

## Not ported

Nothing is left out, apart from what `msb.md` lists for all games.

## C# bugs

- **Where:** Region, a new one **Problem:** Its data is only written if it was read from a file, so everything set in it is lost **Handled by:** Written. An empty kind has no offset
- **Where:** Region without data in the file **Problem:** What is set in it is lost **Handled by:** It gets data once that differs from what C# shows for none, or once the region becomes another kind
- **Where:** Region.WindSFX without data **Problem:** WindAreaName is the first region of the map **Handled by:** None
- **Where:** Region.Sound without data **Problem:** Reading fails on a null list **Handled by:** Reading fails, with a message
- **Where:** Route.Name **Problem:** Read, then forgotten, so saving loses it **Handled by:** Kept
- **Where:** Event.PatrolRoute, a new one **Problem:** Writes 64 region names where 24 are read **Handled by:** 24
- **Where:** Part without a struct its kind has (Gparam, SceneGparam, Grass, UnkT58, UnkT90, UnkTA0) **Problem:** Read, but can't be saved. One that its kind doesn't have is lost **Handled by:** Reading fails, unless asserts are ignored: then the missing struct is that of a new part
- **Where:** Event without data, though its kind has some **Problem:** Read as zeros, so it refers to the first part or region, and is saved like that **Handled by:** Reading fails, unless asserts are ignored: then it has the data of a new event
- **Where:** EnvMapPoint.EnvMapNumber below version 52 **Problem:** The file has no place for it, so a value is lost **Handled by:** The same

## Deliberate differences

- What "Handled by" says above
- With asserts ignored, another version of a param is kept, as in C#

## Changed existing

- src/dsl.rs, src/file.rs: a count and an offset can have the same name
- src/file.rs, `WriteCx`: in Dark Souls II a bone without a name adds no blank one
- parity/MsbTables: kinds with a negative number are read as signed; offsets that the writer tests again are hidden fields; structs that can be null are an `Option`; conditions of `HasTypeData` are worked out as a whole; an enum whose default can't be read gets the first value. The tables of the finished games stay as they were
- parity/MsbFixtures.cs: `Hidden`, which fills private properties
- tests/common/mod.rs: hidden fields inside structs are put back after JSON

## Tests

- `cargo test -p sb-msb --test ac6`. The fixtures are those of the other games, and versions 45 and 51, regions of each kind with and without data, enemies with and without the struct, and routes
- 1,698 damaged maps compared with C#, with and without asserts, among them the offsets that the hooks look at. A run with 24,000 also agreed; it isn't kept
- What is kept has its own tests, as C# has nothing to compare with

## Unverified

- No real game file was tested. A real map with an event or a part that lacks its data would be refused: see "C# bugs"
- Only run on Linux x64
