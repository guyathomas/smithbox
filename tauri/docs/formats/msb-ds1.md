# Port: msb, Dark Souls

The engine, its API and how the tests work are in `msb.md`. This covers the module `ds1` of sb-msb, the C# class `MSB1`.

## Ported

- Every kind of model, event, region and part, with 32-bit offsets and Shift JIS names
- Both byte orders, as `MapFile::big_endian`
- The padding after the texts of a part, which take at least 0x14 bytes
- The indices that C# shows beside names. They are filled in when reading; only the names count when writing

## Not ported

Nothing is left out, apart from what `msb.md` lists for all games.

## C# bugs

- **Where:** Part.Collision, EnvLightMapSpotName **Problem:** If several environments have the same name, the collision gets the first of them on save. If the environment has no name, the collision loses it **Handled by:** The collision keeps its environment. The reference then says which one, as in `name {2}`. See `msb.md`

## Deliberate differences

- What "Handled by" says above
- `matches` recognizes a file by the name of its first param. C# has no check
- With asserts ignored, another version of a param is kept. C# writes 0
- SpawnPointIndices and SpawnPartIndices of a new generator are zeroes, where C# has none until it is written

## Tests

- `cargo test -p sb-msb --test ds1`. Fixtures are from `parity/Generators/MsbDs1Fixtures.cs`, all in both byte orders: an empty map, two of every kind, duplicate names, and parts with texts of every length around the limit and Japanese names; also new entries
- 1,500 damaged maps compared with C#. A run with 48,000, with numbers in the byte order of the file, also agreed; it isn't kept

## Unverified

- No real map was tested, of either release
- Only run on Linux x64
