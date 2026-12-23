# Check: fbx

What the agent that checked it reported. No fault was found in reading files or in the nodes that are written, and two small ones in the numbers.

## Found and fixed

- **Where:** src/dotnet.rs **Problem:** Where two texts of the same length are equally close to a number, .NET writes the one that ends in an even digit and Rust the larger: `-22.545242309570312` and `-22.545242309570313`. Of 5,000 sets of random numbers, 367 had one. It shows where a number is read as text. **Fix:** The even one is taken. The texts in the unit test are .NET's.
- **Where:** src/numerics.rs, src/export/mesh.rs **Problem:** A bind matrix without an inverse gave Rust's NaN in the file, which has another sign than .NET's. **Fix:** .NET's NaN is written. Test: exports_have_the_same_bytes, with the new inputs.
- **Where:** src/import.rs **Problem:** `is_leaf_bone` was private, but HavokInterchange.FromImport needs it to name the joints that a skeleton doesn't have. **Fix:** It is public and takes a name, as in C#. Test: leaf_bones_are_known_by_their_name.
- **Where:** src/scene/read.rs **Problem:** Takes that share a layer each had a copy of what it drives. A file of 637 KB with 3,000 takes and 3,000 curve nodes on one layer used 690 MB and 1.9 seconds. **Fix:** They share it, too: 0.04 seconds. Test: takes_can_share_a_layer.
- **Where:** src/import.rs, read_skeleton **Problem:** The time grew with the square of the models above joints: 7 seconds for 40,000 models. **Fix:** The nearest joint above each model is found in one pass: 0.2 seconds.
- **Where:** src/ascii/lexer.rs **Problem:** An error message had the whole text that was in the wrong place, which can be as large as the file. **Fix:** It says "a text in quotes".
- **Where:** src/euler.rs **Problem:** A comment said that products with 0 matter for NaN and the sign of 0. They don't: 48,000 combinations of angles and orders gave the same bits without them. **Fix:** They are gone.
- **Where:** tests and VisualFbx.cs **Problem:** 26 of about 95 deliberate faults passed every test. Three can't be noticed from outside: the length in the check for the magic, the limit of 2 GB for an array (damaged sizes fail later as well) and a clamp far outside what files have. Two were in code that wasn't needed and is gone. The other 21 had no test. **Fix:** These are covered now, and all are caught:
  - generator: 60 more exports with frame rates of 120, 100, 50, 48, 30.0004 and 30.004, more tracks than joints, zeros of either sign, scales next to 1, half turns, weights that are NaN and bind matrices without an inverse; Euler angles as far from one set as from the other; determinants close to 0; versions in ASCII files that don't fit 32 bits
  - by hand: nodes without an end marker, arrays packed as tightly as deflate can, names with two separators, arrays beside other values, two takes with one id, two curve nodes for one property, versions 6.9 and 7.0, mirrors, and float tracks with more than one number
- **Where:** tests/fixtures/fbx/scenes **Problem:** The 16 files random44 to random59 were committed, but neither the generator nor a test used them. **Fix:** The generator makes 60 random scenes, and all are compared. The files came out the same.

All older fixtures are byte-identical after regenerating. Only lines were added.

For the later swap to `sb_io::numerics`, functions of numerics.rs are now named as there (`from_quaternion`, and `invert`, which gives an Option), and what only this crate needs has moved out.

## Found and left

- `sb-params/src/dotnet.rs` and `sb-scripts` (tae/template.rs) write numbers as text in their own way, with the same rule for the even digit. One shared function would do for all three crates.
- NaN that arithmetic makes from NaN or infinity in the input can have the other sign than in C#. It is all that differs in exports of absurd input. Numbers of real clips aren't affected.
- A take is refused if its scene has models in a circle, even if C# would never have looked at them.
- `export` is stricter than C# about the lengths of tracks: also for tracks beyond the last joint, and for root motion that isn't written.
- C# compares the start of property names ("Lcl ") by the rules of the system's language, Rust by bytes. Only a name with characters that such rules ignore, such as a zero-width space, could differ.
- 3,000 clips of one name take 1.5 seconds, as the names get one more `_` each. C# does the same.
- A compressed array may grow to 1,032 times its size, up to 2 GB, as deflate can do that. Only what is larger is refused at once.
- Neither Smithbox nor its tools have C# tests for FBX that could be run beside these.
- HavokInterchange also needs `Matrix4x4.Decompose`. This crate has no use for it, so it should come with `sb_io::numerics`.
- README's crate table still has no row for sb-fbx.

## Checked and right

- Each C# file line by line beside the Rust, and what the rest of the app uses from it: AnimationFbxTool, HavokInterchange and FlverInterchange. `is_leaf_bone` was all that was missing.
- The fault with scale curves is real, and the correction is right. HavokInterchange writes scaled rest poses, and its clips may well have a scale of 1 on such joints. C# leaves out the curves then, and the joint keeps the scale of its rest pose. The bytes differ from C#'s only for clips with such a joint.
- Exact bytes of what is compressed, for up to 400,000 values of five kinds, and which wrong checksums are noticed.
- The report said two things that weren't so: a joint that is its own parent is a root in C#, not a matrix of zeros, and `dotnet.rs` didn't write all numbers as .NET does. Both are corrected.
- The author hadn't tried whether C# reads the files that Rust writes. It does: for 2,000 random exports, including some with corrected scale curves, C# reads the same nodes, scene and takes as Rust, and writes the same bytes again.

A scratch copy of the generator with stranger input ran after all changes, with seeds that weren't used before. C# and Rust gave the same result for all of these but the last:

| What | Cases |
| --- | --- |
| Documents of any nodes, written in several versions | 2,000 |
| The same with changed bytes | 1,600,000 |
| ASCII files of random parts | 100,000 |
| Scenes, scenes with changed nodes, scenes as ASCII | 26,000 |
| Scenes with changed bytes | 150,000 |
| Matrices, inverses, angles | 50,000 |
| Numbers as text | 20,000 |
| Exports | 6,000 |

20 of the exports differ, all in nothing but the sign of NaN. Several hundred thousand more cases ran before the last changes, after which all matched as well, among them zlib streams with changed bytes and arrays of many megabytes.

The same kinds ran in a debug build with overflow checks, 136,000 cases, without a panic. Lists made to be huge (comments, names, texts, takes, models) are read in half a second at most.

## Not verified

- No file of a real program (Blender, Maya, the FBX SDK, DSAnimStudio) and no real game animation or model was available, as the author says. Someone should export a clip with a mesh and open it in Blender, and import a file that Blender saved.
- Built and tested on Linux x64 only. The case where the system's sine or arc tangent differs from that of the fixtures' machine, perhaps on Windows, was read, but not run.
- What the FBX SDK makes of the files was not tried. The bytes are those of the C# app.
