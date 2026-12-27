# Animation, textures and materials: where they stand and what comes next

For whoever goes on with the crates `sb-anim`, `sb-clip`, `sb-texture`, `ed-material`, `ed-texture` and the folder `animation_data` of
`sb-resources`. It needs no knowledge of an earlier session. State of 2026-12-23.

## Done

In [PR 70](https://github.com/guyathomas/smithbox/pull/70), branch `claude/project-thread-xdqgfa`:

| Package | Where | What it does |
|---|---|---|
| `havok-anim-codec` | `sb-anim` | Reads and plays the Havok clips of every game but Dark Souls II, which has none. Encodes and replaces them for all but Dark Souls (Prepare to Die) and II |
| `havok-pose-layers` | `sb-clip/src/pose_layers` | Which clips a behavior graph plays beside an animation, with weights and bone masks |
| `renderer-animation-data` | `sb-resources/src/animation_data` | Skeletons, the clips of a model with its binders, poses, root motion, cutscenes, rumble cameras |
| `visual-texture-codec` | `sb-texture` | Decodes, imports, encodes, resizes and exports textures of every game, makes mipmaps, replaces cells in a sheet, grows a sheet. Two checks: `-check.md` and `-blocks-check.md` |
| `visual-material-core` | `ed-material` | The backend of the Material Editor: materials of the project and the game, edits, views, properties, checks, search with mass edit, scans, saving |
| `visual-material-ui` | `ed-material`, `ui/src/editors/material` | The page of the Material Editor ([doc](../packages/visual-material-ui.md)) |

Each was written by one agent and checked by another against the C# app, with made-up files. The reports are `formats/<package>.md` and
`formats/<package>-check.md`. Where the two differ, the check is right.

Nothing is half done: there is no unfinished branch of this part.

## Next, in this order

1. **`havok-anim-clip`** (`sb-clip`): clips that can be edited. Written, with a report in [packages/havok-anim-clip.md](../packages/havok-anim-clip.md).
2. **`visual-texture-core`** (`ed-texture`): the backend of the Texture Editor. Written, with what its pages have to know: [packages/visual-texture-core.md](../packages/visual-texture-core.md). Its page: [packages/visual-texture-ui.md](../packages/visual-texture-ui.md). The layouts of icon sheets: [packages/visual-texture-layout.md](../packages/visual-texture-layout.md). The movies: [packages/visual-texture-gfx-ui.md](../packages/visual-texture-gfx-ui.md).
3. **`havok-anim-session`** (`ed-animation`): the backend of the Animation Editor. Written, with what its page has to know: [packages/havok-anim-session.md](../packages/havok-anim-session.md).
4. `havok-anim-editor-ui` (wave 4): the lists and the Clip tool. Written: [packages/havok-anim-editor-ui.md](../packages/havok-anim-editor-ui.md). `havok-anim-timeline-ui`: the timeline, the curves and the Bones tool. Written: [packages/havok-anim-timeline-ui.md](../packages/havok-anim-timeline-ui.md). `havok-anim-tools-ui`: the other tools but FBX. Written: [packages/havok-anim-tools-ui.md](../packages/havok-anim-tools-ui.md).
5. `renderer-animation`, which is `ModelAnimator.cs` over `ModelPose`. Written: [renderer-animation.md](../formats/renderer-animation.md).
6. Wave 6: `visual-material-merge`, `visual-material-reloader`, `visual-scaleform-reloader`. That their C# isn't in the crates yet is no gap.

A BC7 encoder on the graphics card can wait until the 4 to 6 seconds for a sheet of 4096 x 2048 bother somebody. The C# has one, on Windows
only. The BC7 arm of `compress` in `sb-texture/src/compress.rs` is the one place for it.

## What other packages have to know

- **sb-texture** works on bytes, knows nothing of projects, and uses all cores: call it in a task. `TextureError`, of whole operations, has the
  texts of the C#. `CodecError`, of the functions below them, has only DirectXTex's code.
- **BC6H and BC7** are encoded by code of our own, so the bytes differ from the C#'s. For BC7, over 27 made-up images: 46.6 dB, against 44.1 for the
  slow mode of DirectXTex (what the C# uses with a graphics card) and 40.4 for the quick one (without). About one block in ten is worse.
- Imported JPEG files and exported JPEG and WEBP files differ a little from the C#'s too. DDS files, BC1 to BC5, resizing, mipmaps and which blocks a
  patch changes are the same to the byte. `formats/visual-texture-codec.md` has the list.
- **AnimationPackage** reads and unpacks binders, and the first `clip(index)` decodes: both in a task, never in an `edit`.
- **Matrices** of `animation_data` are .NET's, with vectors as rows. Convert them where they go to the renderer.
- **BehaviorPoseGraph** is a copy of what a document held. Make a new one when the document was edited. The C# uses it in Time Act
  (`TimeActBehaviorLayers.cs`), not in the behavior viewer, although the maps say so.
- **sb_io::numerics** calls a library function for each fused multiply-add on x86: 100 ns or more for a matrix product. `animation_data/pose.rs` has a
  private product with the same bits that uses the processor's FMA when there is one. Move it to `numerics` if others need many products.

## Traps

- Build the C# app once and let all generators use it, from `tauri/`, with `<A>` and `<B>` as folders outside of the repository:
  ```
  dotnet build parity-app -c Release-linux -p:Only=None --artifacts-path <A>
  dotnet run --project parity-app -c Release-linux -p:Only=<Generator> \
      -p:AppBinaries=<A>/bin/Smithbox.ParityApp/release-linux --artifacts-path <B> -- <Generator>
  ```
  The first takes minutes, the second seconds. DirectXTex works that way on Linux too, but only its encoders for the processor.
- With `AppBinaries` the Havok registry files are missing. The generators set `HavokProfile.ResourceFolder` to the source folder.
- `System.Numerics` of .NET 10 fuses multiply and add in some methods only. Use `sb_io::numerics`, never plain formulas.
- The C# of a damaged Havok file can run for minutes or take all memory. Give scratch comparisons a time and a memory limit.
- The macOS and Windows checks of `ci/check.sh` find faults that Linux doesn't show, such as an import that only x86 needs. Run them for a crate on its
  own before the whole: `cargo clippy --locked --all-targets --target aarch64-apple-darwin -p <crate> -- -D warnings`, with `ci/no-cc.sh` as the C compiler.
- The root `.gitignore` hides new folders named `build` or `release` without a word.
- Agents that one session starts share one scratch folder. Give each a folder of its own, or they overwrite each other's scripts.
- Changing the code on purpose, one place at a time, and looking whether a test fails found more gaps in tests than reading did.

## Small things left open

- `sb-anim` keeps to itself how many tracks the data of a quantized clip has. A made-up file can therefore take 256 MB per clip in
  `animation_data`. Making that number public would let `scene` count exactly.
- One fix has no test that fails without it: `block_of` in `animation_data/clip.rs`, for -2147483648 frames per block.
- A plan of `BehaviorPoseGraph` can be cut at its work limit (64 MB), and nothing says so. Of 1,200 random graphs one reached it, a cyclic one.
- Six files sort names with plain `to_uppercase`: `sb-settings` (`settings/localization.rs`), `ed-tae` (`tae_data/assets.rs`), `sb-maps`
  (`meta/files.rs`), `ed-param` (`assets/source.rs`), `ed-model` (`model_core/meta.rs`) and `sb-servers` (`mcp_host/tools/files.rs`). .NET leaves ß, ı and ſ
  as they are, so such names are in another order there. `to_upper` in `animation_data/package.rs` has the right rule and would be better off in
  `sb_io::encoding`. This is from reading: nobody has seen a real file with such a name.
- `load` in `ed-param/src/bank/loading.rs` may show params as they were before a save, if the user edits and saves while they are read again, and
  the next save would then write the old values. `ed-material/src/bank/loading.rs` had the same fault and reads again now. This is from
  reading, nobody has tried it in `ed-param`.
- What the check of `ed-material` left is in its report, "Found and left": older undo steps that can stay blocked after another view was closed, and binders
  with several files of one name that another program changed.
- The table of crates in `README.md` lacks the new ones and says "animation data (to come)" for `sb-resources`.

## Never verified

No real game file was ever read, and only Linux on x86-64 was tried. None of it holds up other work. The lines for the maintainer; when they
go into `PROGRESS.md`, they take the next free numbers there (the lists ended at G39, O5 and W19):

| | What to try with real game files | Rests on it |
|---|---|---|
| G | Animations play: a character of Dark Souls III and one of Elden Ring, the Elden Ring player with its many binders, a variant such as `c2041`, `c3290` of Dark Souls Remastered, a character of Demon's Souls, an asset with several models, a cutscene of Sekiro. None is refused for being too large: the limits (2^26 values, 2^25 transforms, 1 GB for a cutscene) are guesses. The test characters of Demon's Souls, such as `c0100`, open without animations, as in the C# program. Can be tried once a viewport plays animations | Animation Editor, Time Act Editor, every animated model |
| G | An edited clip and an edited cutscene camera, saved, play in the game. Can be tried once the Animation Editor has its export | every save of animations |
| G | The clips that play beside an animation of `c0000` are the same as in the C# program's Time Act Editor, for Elden Ring, Nightreign, Sekiro, Dark Souls III and Bloodborne. Can be tried once the Time Act Editor plays animations | its layered preview |
| G | Textures of each game open, and one exported and imported again looks the same. Can be tried once the Texture Editor has its page | Texture Editor, icons, small pictures |
| G | An icon put into a sheet of Elden Ring (BC7) looks right in the game, and no worse than one put in by the C# program. Can be tried now | every edit of BC7 and BC6H textures |
| G | A material of Elden Ring or Armored Core VI, changed and saved: the game shows it, and the C# program shows it as the only difference. The same for Demon's Souls (`mtd.mtdbnd` and `.dcx`), Dark Souls and its unpacked Prepare to Die Edition. Can be tried now | every save of materials |
| G | Both scans of the Material Editor on a whole game: how long they take, and whether the C# program reads the two files that they leave. Needs the same page | uses of materials and textures |
| O | With the real Oodle library: the animation, model and material binders of Elden Ring and Armored Core VI open, and the material binders save. Needs the pages above | animations and materials of the newer games |
| W | The tests of `sb-anim`, `sb-clip`, `sb-resources`, `sb-texture` and `ed-material` pass on Windows, where sines, tangents and powers can differ in the last bit (can join W9) | nothing in the program yet |
| W | Optional, for a developer: the generator `VisualTextureCodec`, run on Windows into a scratch copy, and the tests of `sb-texture` against its files. The C# scales some formats through Windows itself (WIC), so small differences are expected | mipmaps of imported textures |

One question for the maintainer: the scaling of cells in `sb-texture` (`resample.rs`) is ported from the source of ImageSharp, whose Six Labors
Split License 1.0 gives open source programs the Apache License 2.0. The notices name it. Is that fine? If not, it has to be replaced, and scaled
cells then differ from the C#'s.
