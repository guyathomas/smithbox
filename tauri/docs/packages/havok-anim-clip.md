# havok-anim-clip: clips that can be edited

For the agent that writes it. Not started on 2026-12-23. Goes into `crates/sb-clip`, beside `pose_layers`, as modules of its own. No
commands, no project, no undo: those are `havok-anim-session`.

## What to port

In `src/Smithbox.Program/Utilities/Havok/`, about 3,000 lines: `EditableClip` (815), `EditableClipOperations` (938), `SkeletonRetarget` (500),
`LimbIk` (342), `ClipConstraints` (189), `TimeMap` (136), `OffsetLayer` (59), `BoneOffsetKey` (31).

- Also `ClipImportSource` with `ImportRootMotion` and `ImportMissingBones` from `Utilities/Interchange/Interchange.cs`. A clip holds one, and
  the work files of `havok-anim-session` store it, though the file itself belongs to `havok-anim-fbx`. `InterchangeHandedness` is in `sb-fbx`.
- Not `NewAnimSkeleton`, `NewHavokAnimation` and `NewHavokAnimation_SplineCompressed`: only each other use them.
- `HavokClipWriter`, `SplineCompressed*` and `NewBlendableTransform` are in `sb-anim` already.

Read first: `map-havok.md` §6.1 (a clip never changes, each edit makes a new one and undo swaps them, so keep the frames in `Arc`s) and
§6.3 (the work files that hold layers and keys), `map-havok-2.md` §12.1 (how to verify). Then the callers:
`Editors/Animation Editor/Framework/AnimationEditActions.cs`, and the folders `Data` and `Tools` there. Comments in the C# cite documents that aren't in
the repository.

## How it fits

- **Dependencies** to add to `sb-clip`: `sb-anim`, `sb-resources`, `sb-io`, `sb-containers`, and `sb-params` for `format_f32` and `parse_f32`,
  .NET's "R" format, which `TimeMap` uses. `crates.txt` allows them.
- **Reading** (`EditableClip.Read`) needs more than the decoded `Clip` of `animation_data`: the binding's tracks, and the axes of the root motion.
  Unwrap the file (`sb_containers::unwrap_dcx`), read it with `HavokDocument::read` and the compendium, then use `sb_anim::views::{bindings,
  reference_frames}`. `package.file(index)` and `package.compendium(index)` give the two files.
- **Playing** (`ToPlaybackClip`): `Clip::from_frames`. It leaves the root motion out without a word, so set `clip.root_motion` to
  `RootMotion::new(samples, duration, up)` afterwards.
- **Writing** (`EditableClip.Write`): `sb_anim::replace_clip`, on the document that was read. For characters pass
  `SplineEncodeSettings::for_character_clips()`: `ClipOptions::default()` has the settings for cutscene cameras, which give other bytes and larger files.
- After `replace_clip`, `views::animations`, `bindings` and `reference_frames` also list the replaced objects, unlike the C#'s `ObjectsOf`.
  `edit::container_bindings` finds the current ones.
- Which games can be written, and how, is in `sb-anim/src/edit.rs` (`writes_spline`, `writes_interleaved`).

## How to check it

The eight files need little of the program, so a generator `parity-app/Generators/HavokAnimClip.cs` can call them directly. Compare whole clips after
each operation, bit for bit on Linux, where both sides use the same C library. What went through a sine, `Asin`, `Acos`, `Atan2`, `Exp` or `Slerp`
needs a tolerance on Windows, as in `sb-resources/tests/animation_data/main.rs`. `MathF.Round` rounds halves to even (`round_ties_even`).
