# Port: msb, Bloodborne

The engine, its API and how the tests work are in `msb.md`. This covers the module `bb` of sb-msb, the C# class `MSBB`.

## Ported

- Every kind of model, event, region and part
- The padding after the texts of a part: short ones fill 0x3C bytes, longer ones end at a multiple of 8
- The eight flags of a part that share a byte
- `Other` parts, whose number is always 0

## Not ported

Nothing is left out, apart from what `msb.md` lists for all games.

## C# bugs

- **Where:** Part.Enemy and Part.DummyEnemy, PatrolInfoName **Problem:** If several patrols have the same name, or names that only differ by case, the enemy gets the first of them on save. If the patrol has no name, the enemy loses it **Handled by:** The enemy keeps its patrol. The reference then says which one: `path {2}`, or ` {1}` for one without a name. See `msb.md`

## Deliberate differences

- What "Handled by" says above
- With asserts ignored, another version of a param is kept. C# writes the usual one

## Tests

- `cargo test -p sb-msb --test bb`. Fixtures are from `parity/Generators/MsbBbFixtures.cs`: an empty map, two of every kind, duplicate names, parts with texts of every length around the limit and each flag on its own, new entries, and enemies whose patrols share a name, with what the C# makes of them
- 1,200 damaged maps compared with C#. A run with 24,000 also agreed; it isn't kept

## Unverified

- No real map was tested, and unlike for most games the C# doesn't claim to keep every byte of one
- Only run on Linux x64
