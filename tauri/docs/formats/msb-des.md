# Port: msb, Demon's Souls

The engine, its API and how the tests work are in `msb.md`. This covers the module `des` of sb-msb, the C# class `MSBD`.

## Ported

- Every kind of model, event, region and part. Files are big-endian with 32-bit offsets and Shift JIS names
- The trees (`MAPSTUDIO_TREE_ST`), as `MapFile::trees`. All their values are kept as they are
- The padding after the texts of a part, which take at least 0x10 bytes

## Not ported

Nothing is left out, apart from what `msb.md` lists for all games.

## C# bugs

None found. Every list is written, and the reader and writer agree.

## Deliberate differences

- `matches` recognizes a file by the name of its first param. C# has no check
- With asserts ignored, another version of a param is kept. C# writes 0

## For the Map Editor

- Two things may hold indices that nothing updates, in C# as here: `UnkShorts` of a tree, probably of parts, and `PointLightID` of a light, which is that of a region. They can be wrong once entries are added, removed or put in another order

## Tests

- `cargo test -p sb-msb --test des`. Fixtures are from `parity/Generators/MsbDesFixtures.cs`: an empty map, two of every kind, duplicate names, parts with texts of every length around the limit, Japanese names, trees with 0 to 8 numbers, and new entries
- 1,200 damaged maps compared with C#. A run with 24,000, with numbers in the byte order of the file, also agreed; it isn't kept

## Unverified

- No real map was tested, and unlike for most games the C# doesn't claim to keep every byte of one
- What the numbers in the trees mean
- Only run on Linux x64
