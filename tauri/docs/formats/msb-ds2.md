# Port: msb, Dark Souls II

The engine and the rules for every game are in `msb.md`. This covers the module `ds2` of sb-msb, the C# class `MSB2`.

## Crate

- sb-msb, module `ds2` (tauri/crates/sb-msb/src/ds2), with its hooks in `hooks.rs`
- Generator of the fixtures: parity/Generators/MsbDs2Fixtures.cs

## Ported

- Every kind of model, event, region and part, and the part poses
- The three forms of the file, in `MapFile::format`: Scholar of the First Sin (64-bit, with a header), and the first version on PC and on consoles (32-bit, without a header, little- and big-endian)
- The routes, layers and bone names, which C# doesn't show. Poses refer to bones by name
- The smallest size of a part's name

## Not ported

Nothing is left out, apart from what `msb.md` lists for all games.

## C# bugs

- **Where:** Event.Shadow, LightID and ParsedDepthOffset **Problem:** Read, but written as 0 **Handled by:** Kept
- **Where:** Region (3 values), Region.Light (1) and Region.Wind (2) **Problem:** Read, forgotten and written as 0 **Handled by:** Kept in the hidden fields `ignored1` and so on
- **Where:** MapstudioBoneName **Problem:** Names that no pose uses are lost on save **Handled by:** Kept, and written last
- **Where:** PartPose.Bone without a name **Problem:** Can't be written **Handled by:** Written as an index of -1
- **Where:** Part.Collision, a new one **Problem:** Its HitFilterID is 0, which can't be read again **Handled by:** Automatic (255)
- **Where:** Event.Light, a new one **Problem:** Has null arrays and can't be written **Handled by:** Zeros
- **Where:** `Is` **Problem:** Doesn't recognize the versions without a header, which have nothing to tell them by **Handled by:** The same in `matches`. They can be read when it is known what they are

## Deliberate differences

- What "Handled by" says above
- With asserts ignored, another version of a param is kept. C# writes the usual one

## Changed existing

See `msb-ac6.md`, which was written together with this.

## Tests

- `cargo test -p sb-msb --test ds2`. Every fixture is there in all three forms: those of the other games, and `branches` with names of parts around the smallest size and poses that share bones, or have none
- 3,600 damaged maps compared with C#, with and without asserts. A run with 54,000 also agreed; it isn't kept. What C# loses is taken out before comparing
- What is kept has its own tests, as C# has nothing to compare with

## Unverified

- No real game file was tested
- Only run on Linux x64
