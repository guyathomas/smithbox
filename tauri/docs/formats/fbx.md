# Port: visual-fbx

What the agent that wrote it reported, corrected where the check (`fbx-check.md`) found it wrong.

## Crate

sb-fbx

## Ported

From `src/Smithbox.Program/Utilities/Fbx/`:

- FbxNode.cs, FbxDocument.cs: node.rs and document.rs, the tree of nodes with typed values
- FbxBinary.cs: binary.rs and zlib.rs, reading and writing with 32-bit and 64-bit offsets, compressed and raw arrays, and the footer
- FbxAscii.cs: ascii.rs and ascii/lexer.rs, reading 6.x and 7.x files
- FbxScene.cs: scene/, with models, properties and their templates, takes, curves, axes, units, frame rate, bind pose and world matrices
- FbxEuler.cs: euler.rs, all six rotation orders and angles that follow those of the frame before
- FbxAnimationExport.cs: export/, with joints, clips as takes, root motion, float tracks and skinned meshes
- FbxAnimationImport.cs: import.rs, a take sampled into game space, root motion candidates and names without namespace

From `src/Smithbox.Program/Utilities/Interchange/Interchange.cs`: interchange.rs, with the transform, joint, skeleton (RestWorld is `rest_world`), clip, mesh, handedness and InterchangeConvert (now methods of `InterchangeHandedness`).

numerics.rs has the matrix and quaternion methods of System.Numerics that these use, with the same bits as .NET 10 on x64. dotnet.rs writes numbers as .NET does. Both are private, except for the type `Matrix4x4`.

## Not ported

- **Item:** ClipImportSource, ImportRootMotion, ImportMissingBones in Interchange.cs **Reason:** They belong to the Animation Editor's package. The FBX code doesn't use them.
- **Item:** FbxDocument.Load(path) and Save(path) **Reason:** Files are up to the caller: `from_bytes` and `to_bytes`.
- **Item:** FbxDocument.Difference, CountNodes, ToString of nodes and values, FbxProperty.AsBool, AsRaw, AsFloatArray, AsIntArray, FbxScene.Roots **Reason:** Nothing in the app calls them. Documents and nodes can be compared with `==`, which compares floats by their bits.
- **Item:** SentinelRuleMismatchNodes **Reason:** Only a text for diagnostics. The number of such nodes is kept as `unusual_end_markers`.

## C# bugs

The first and the array count of ASCII files were seen when running C#, the others in its code.

- **Where:** FbxAnimationExport, AddChannels **Problem:** Scale curves are only written if a frame's scale isn't 1. If the rest pose is scaled and the clip isn't, the file has no scale for the clip, and the joint keeps the rest pose's. An import shows it, and other programs should read it the same way. **Handled by:** Scale curves are also written if the rest pose is scaled. Files without such joints have the same bytes as before. These clips are left out of the comparison and tested by a round trip.
- **Where:** FbxAnimationExport **Problem:** A clip whose tracks have another number of frames than the clip gives a file with curves that don't fit their key times, or an exception. The same goes for meshes without a normal or weights for each vertex. **Handled by:** An error that says which clip or mesh it is.
- **Where:** FbxAscii, ReadArray **Problem:** Room for an array is reserved by the count in the file: `*2147483647` asks for 16 GB. **Handled by:** The count is only compared with what was read. The generator sets a heap limit so that C# fails quickly.
- **Where:** FbxBinary, array values **Problem:** The memory for a compressed array is reserved before the data is looked at, up to 2 GB for a few damaged bytes. **Handled by:** A size that the compressed bytes can't reach (1032 times their number) is an error.
- **Where:** FbxBinary and FbxAscii **Problem:** Nesting has no limit, so a damaged file overflows the stack and ends the program. **Handled by:** More than 512 levels are an error, for reading and writing.
- **Where:** FbxScene.World and FbxAnimationImport.Sample **Problem:** Models that are their own ancestors overflow the stack. **Handled by:** Such a scene is an error.
- **Where:** FbxAnimationImport.Sample **Problem:** A damaged time span can ask for any number of frames. **Handled by:** A take of more than 16 million matrices (1 GB) is an error. That is half an hour of 300 joints at 30 frames per second.
- **Where:** InterchangeSkeleton.RestWorld **Problem:** Joints in a circle of two or more get matrices of zeros, and a very long chain overflows the stack. A joint that is its own parent is taken for a root, but the export connects its model to itself. **Handled by:** Circles, also of one joint, are an error. A long chain works. HavokInterchange.ParentOf already gives such joints no parent, so the app never makes them.

## Deliberate differences

- `export` takes the creation time as an input, `FbxExportSettings::created`. C# reads the clock. The default is 1970-01-01 10:00, which both write into the file's other date field.
- A parent index that doesn't exist is an error. C# takes the joint for a root.
- Notes and messages write numbers with a point in every language. C# uses the system's language for the notes about frame rates.
- Only the digits 0 to 9 count in Blender's `.001` suffix and in the version comment of ASCII files. .NET also takes the digits of other scripts, and a suffix before a final line break.
- An imported take has its joints as a list with parent indices and rest poses, instead of three collections by name. Root motion is one optional value with its node's name.
- Kept from C#: a take so long that its number of frames doesn't fit 32 bits is read as one frame.
- Kept from C#: whether a wrong checksum of a compressed array is noticed depends on where .NET's buffer of 8 KB ends.
- Kept from C#: a rotation that keeps turning the same way in a clip becomes ever larger angles. After hundreds of turns the 32-bit curves lose accuracy (about 0.03 degrees after 1,000 turns).

## Api

```rust
use sb_fbx::{export, FbxDocument, FbxExportSettings, FbxImportSettings, FbxImportedTake, FbxScene};
use sb_fbx::interchange::*;
```

Read a file and say what it holds:

- `FbxScene::from_bytes(&bytes)?` reads binary and ASCII files of version 7. Older ones give an error that says to save the file as FBX 7. `FbxDocument::from_bytes` reads version 6, too, but only as nodes.
- `scene.stacks` are the takes (`name`, `start`, `stop`), `scene.models` all models by id (`name`, `kind`, `parent`), and `axis_summary()`, `frame_rate`, `creator` and `comment` describe the file.
- `root_motion_candidates(&scene)` lists the models that can be root motion.

Import a take:

- `FbxImportedTake::sample(&scene, &FbxImportSettings { handedness, take, frame_rate, root_motion_node })?`
- `world_of(name)` has a joint's world matrix for each frame, `is_animated(name)` says whether the take moves it, and `animated_root_motion()` and `floats` have the rest. `joints` is the file's skeleton with its rest pose. `notes` are for the user.
- Names are compared by `normalise_name`, without a namespace and Blender's `.001`. `is_leaf_bone(name)` says whether a joint is one that Blender adds at the end of a chain: `joints` leaves these out, but `world_of` has them.

Export:

- `export(&skeleton, &clips, &FbxExportSettings { handedness, root_motion_node, creator, meshes, created })?` gives the document and an `FbxExportResult` with counts for a message. `document.to_bytes()?` is the file, version 7.4.
- Clips and meshes are in game space: left-handed, Y up, metres. `InterchangeClip::tracks` has a list of transforms or None for each joint.
- `InterchangeHandedness` is written to settings as `FlipZ` or `FlipX`, the names the C# app uses.

Everything returns `sb_io::Result`.

## Changed existing

- tauri/Cargo.lock: three dependencies of the sb-fbx package. No package is new.
- THIRD-PARTY-NOTICES.txt: one line for crc32fast, equivalent, hashbrown and indexmap, which were in use but missing.
- For the merge: README's crate table has no row for sb-fbx.

## New dependencies

None new in the workspace. sb-fbx uses flate2 1 with zlib-rs, with the same features as sb-containers, indexmap 2 and serde 1 (all MIT OR Apache-2.0, zlib-rs is Zlib).

## Tests

The generator is `parity-app/Generators/VisualFbx.cs`. Two runs give the same files: 120 of them, 1.8 MB. `cargo test -p sb-fbx` has 40 tests:

- Binary: 11 files with every type of value, versions below and from 7500 on, odd bodies, end markers and footers, compared as nodes. 7 of them are written back byte for byte, and 84 more are written in other versions, with compression chosen by the writer, or with every length of padding. 40 arrays of up to 400,000 values are compressed to the same bytes.
- ASCII: 73 small files with the nodes or the failure of C#.
- Damage: four changes of every byte and a cut at every length of three small binary files (5,380 places), 120 random changes of each ASCII file, and 600 of each of 7 scenes. The result is the same nodes, scene and takes, or an error in both.
- Scenes: 64 files, 60 of them random and one of version 6, each sampled four times with other frame rates, handedness and root motion. All values are compared by their bits.
- Numbers: matrices, inverses and Euler angles, by their bits, with determinants close to 0, zeros of either sign and angles that are as far from one set as from another.
- Export: 120 random inputs with up to three clips, root motion, float tracks and meshes have the same bytes as in C#. Half of them also have odd frame rates, tracks without a joint, scales next to 1, half turns, weights that are NaN and bind matrices without an inverse. Five of the files are fixtures. The import of each file has the same values, too.
- Round trip: the first 60 inputs with both kinds of handedness, and a clip of 10,000 frames, come back within 2e-5.

42 deliberate changes of single lines in the Rust were tried. All but two were noticed, one of them by a test that no longer ended. The two showed that products of matrices with any numbers and wrong checksums near the end of the 8 KB buffer had no test. They have one now and are caught. The check tried about 95 more, see `fbx-check.md`.

Files written by Rust are read by C# as the same nodes, scene and takes. The check tried it with 2,000 files, some of them with the corrected scale curves.

Values that depend on sine, cosine and the arc tangent of the system can only be equal by their bits if its functions are those of the machine with the fixtures. The tests find out with `math_functions.txt`. Where they differ, texts are compared with a tolerance, and hashes not at all. Here the comparison was exact. The other way was tried by changing the last bit of each result in euler.rs.

## Unverified

- No file of a real program was available: not of Blender, Maya, the FBX SDK or DSAnimStudio. The scenes follow what these write, as far as the C# describes it. Someone should import an exported clip with a mesh into Blender and an exported file of Blender into Smithbox.
- No real game animations or models were used.
- Built and tested on Linux x64 only. On a processor without fused multiply-add .NET itself gives other last bits.
- The generator only compares takes of up to 3,000 frames.
