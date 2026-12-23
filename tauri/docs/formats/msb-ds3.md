# Port: msb, Dark Souls III

The engine, its API and how the tests work are in `msb.md`.

## Crate

- sb-msb, module `ds3` (tauri/crates/sb-msb/src/ds3), with its hooks in `hooks.rs`
- Generator of the fixtures: parity/Generators/MsbDs3Fixtures.cs

## Ported

- MSB3: every kind of model, event, region and part, and the routes, layers and parts poses
- The bone names, which C# doesn't show. They are in `MapFile::bone_names`; poses refer to them by name
- Which regions have data of their kind: never, always, always but with an offset of 0 (MufflingBox, MufflingPortal), or as `SaveTypeData` says (EnvironmentMapPoint)
- The padding after the SIB path of a part, which is longer for an empty one

## Not ported

Nothing is left out, apart from what `msb.md` lists for all games.

## C# bugs

- **Where:** MapstudioBoneName **Problem:** Names that no pose uses are lost on save **Handled by:** Kept, and written last
- **Where:** MapstudioBoneName **Problem:** The ` {2}` that makes a duplicate name unique stays in the file, so the name is that of no bone. A blank name becomes ` {1}` **Handled by:** Removed when written, as with all other names
- **Where:** PartsPose.Bone without a name **Problem:** Adds a blank name to the file, but doesn't refer to it **Handled by:** The same, so that the bytes are equal. It isn't added again if there is one
- **Where:** Event.PseudoMultiplayer **Problem:** Two bytes after MessageSetType are read and written as 0. Old mods have other values there **Handled by:** Kept in the hidden fields `Ignored1` and `Ignored2`
- **Where:** Part.SibPath **Problem:** It is null in a new part, which is written without the padding of an empty path. Saving it again makes the file larger **Handled by:** The same
- **Where:** PartsPose.PartName **Problem:** Looked up without its owner: a name in other case isn't found, and the message doesn't say which pose it is **Handled by:** Found in any case like all other names, with the usual message
- **Where:** Region.WindSFX without data, with asserts ignored **Problem:** Refers to the first region **Handled by:** The same

## Deliberate differences

- What "Handled by" says above
- With asserts ignored, another version of a param is kept. C# writes the usual one

## Changed existing

- src/param.rs, `BoneNames`: has the names of the file and writes the unused ones last. Dark Souls II will do the same
- src/file.rs, `WriteCx`: a bone without a name adds a blank one
- parity/MsbTables/Emit.cs: a value that C# reads, forgets and writes as a constant is a hidden field now. Elden Ring's tables stay as they were; in Dark Souls II it is about a few bytes of regions
- parity/MsbFixtures.cs: `Outcome` is public
- tests/common/mod.rs: `check_damaged_with`, which first takes out of a map what C# loses

## Tests

- `cargo test -p sb-msb --test ds3`. The fixtures are those of the other games, and `branches` with regions with and without data and poses that share bones, or have none
- 1,200 damaged maps compared with C#, and every region with a missing or unexpected offset, with and without asserts. A run with 18,000 also agreed; it isn't kept. What C# loses is taken out before comparing
- What is kept has its own tests, as C# has nothing to compare with

## Unverified

- No real game file was tested
- Only run on Linux x64
