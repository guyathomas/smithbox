# Port: msb, Sekiro

The engine, its API and how the tests work are in `msb.md`.

## Crate

- sb-msb, module `sdt` (tauri/crates/sb-msb/src/sdt)
- Generator of the fixtures: parity/Generators/MsbSdtFixtures.cs

## Ported

- MSBS: every kind of model, event, region, route and part, and the params that are always empty (layers, parts poses, bone names)
- All of it is generated, without hooks. The versions of the params are kept, and nothing else depends on them
- The extra padding before the data of SoundSpaceOverride, PartsGroupArea and AutoDrawGroupPoint

## Not ported

Nothing is left out, apart from what `msb.md` lists for all games.

## C# bugs

None of its own. Every list is written, and the reader and writer agree.

## Deliberate differences

Only those of `msb.md`.

## Changed existing

None.

## Tests

- `cargo test -p sb-msb --test sdt`. The fixtures are an empty map, one with two of every kind and a value in every field, one with duplicate, blank and Japanese names, one with other versions, and a new entry of every kind
- 1,200 damaged maps compared with C#. A run with 18,000 also agreed; it isn't kept

## Unverified

- No real game file was tested
- Only run on Linux x64
