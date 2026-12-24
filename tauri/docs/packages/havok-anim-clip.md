# havok-anim-clip: clips that can be edited

Written, in `crates/sb-clip/src/editable`. It has no commands, no project and no undo: those are `havok-anim-session`. Not read by anyone else
yet.

| Here | C# (`Utilities/Havok`) |
|---|---|
| `mod.rs`, `edits.rs`, `pose.rs`, `root.rs`, `file.rs` | `EditableClip`, `OffsetLayer`, `BoneOffsetKey`, `ClipImportSource` |
| `operations.rs`, `timing.rs`, and the root motion in `root.rs` | `EditableClipOperations` |
| `limb_ik.rs` | `LimbIk` |
| `constraints.rs` | `ClipConstraints` |
| `retarget.rs` | `SkeletonRetarget` |
| `time_map.rs` | `TimeMap` |

`NewAnimSkeleton`, `NewHavokAnimation` and `NewHavokAnimation_SplineCompressed` weren't ported, as only each other use them.

## For havok-anim-session and the editor

- An `EditableClip` never changes. `edited` gives a new one, and all other edits go through it. The frames, layers and maps are in `Arc`s, so an undo step
  that keeps the old clip costs what the edit changed. `baked()` is kept in the clip.
- `ClipFrames::new` fails unless there are values for whole frames, so a damaged work file is found there. In a root motion C# also takes another number of
  samples than there are frames.
- Making an `EditableClip` from `ClipData` sorts keys and drops empty lists. A work file with several keys on one frame has to choose
  among them itself: C# takes the last.
- `KeyTrack::Root` is -1 in the work files.
- `AnimationReader::document` and `clip_of` are new, so that a file is read once for both the clip and its binding.
- `with_layer_moved` takes the new place, not a step up or down.
- `trimmed`, `retimed`, `reversed`, `spliced` and `mirrored` leave keys where they are. C#'s callers bake first, and so should those here.
- `TimeMap::in_frames` gives the numbers of C#'s `Describe`; the text is the page's.

## Different from C#

- A clip can't have more than 16 million values (`timing.rs`), so a damaged file or a typing mistake fails instead of taking all memory.
- Keys on tracks the clip doesn't have do nothing. In C# baking them fails.
- `mirrored` takes a bone that is its own parent for one without a parent.
- C# lets the caller give `Mirror` another function for the names, which nothing does.

## How it was checked

`parity-app/Generators/HavokAnimClip.cs` edits made-up clips of two skeletons at random and writes each edit with the whole clip that comes of it. Later
edits take the clips of earlier ones. `tests/editable.rs` does the same edits, and every number is the same bit for bit on Linux. The
fixture has 360 edits; 21 other seeds with 1,500 each were also the same (`CLIP_SEED` and `CLIP_STEPS` set them). On Windows sines
are rounded differently, so there the test allows 0.005. That was not tried on Windows.

The clips of `renderer-animation-data`, one or more for every kind of Havok file, are read, edited and written in all formats. The files are the
same byte for byte.

Not checked: clips of the games.
