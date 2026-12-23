# Check: havok-anim-codec

What the agent that checked it reported.

No clip, value or file came out other than in C#, apart from the differences the port names. What was wrong is mostly in the tests:
they missed behaviour that the port's report called covered.

## Found and fixed

- **Where:** tests/anim_codec, files with shared parts **Problem:** Every file of the tests had one container, and no animation or name twice. Six changes to the Rust went unnoticed: taking the last of two bindings with the same name, taking the last container, editing a binding of another container, writing a root motion into an object of another class, replacing the wrong one of two entries for an animation, and keeping the byte order of a quantized clip. New files from C# (`*_shared.hkx`, six SDKs) with ten edits each.
- **Where:** tests/anim_codec, compendium **Problem:** No test edited a file whose types are in a compendium. New: er_compendium.hkx with all 18 edits.
- **Where:** src/spline/encode.rs, SplineEncodeSettings **Problem:** The default tolerances could be changed without a test failing, because the tests take the settings from C#. Now compared: `default_settings_match`.
- **Where:** src/spline/encode.rs and src/clip_writer.rs **Problem:** Not covered: an error of exactly the tolerance, blocks of a middle size (only the largest and the smallest came up), a still rotation that is finer than it is stored, quaternions of about half the length or hardly any, and exact rotations. Eleven new clips from C#, and `a_clip_at_its_tolerance_stays_a_spline`.
- **Where:** src/spline/decode.rs, read_floats **Problem:** The port's report says that `damaged_splines_match` covers float positions near 2^32 that aren't aligned. It doesn't: undoing that fix passed all tests. Nor did any test have a degree above 4 with enough control points (without its check the decoder panics), fewer than no control points, a negative number of float tracks, more offsets than blocks, or THREECOMP24 and STRAIGHT16 in the layout. 19 clips made by hand, with C#'s results: `odd_splines_match`.
- **Where:** src/quantized **Problem:** Not covered: the check that keeps a clip without tracks but with values that move from asking for terabytes, block sizes of 0, and the lengths at which a rotation counts as none or as normalized. New: `counts_of_quantized_clips_are_checked_before_memory_is_taken`, `blocks_have_at_least_one_frame` and two clips from C#.
- **Where:** src/views.rs **Problem:** After an edit `skeletons`, `bindings`, `animations` and `reference_frames` also give new objects and replaced ones. C#'s `ObjectsOf` gives the objects as they were read. That is a trap for whoever looks for "the animation" after `replace_clip`, and it wasn't written down. Now it is, with `container_bindings` as the way around it.
- **Where:** havok-anim-codec.md **Problem:** One difference was missing: `layout::write` refuses a static rotation that doesn't have exactly one stored value, where C# writes the first one.
- **Where:** src/quantized/mod.rs, MAX_VALUES **Problem:** The comment promised 6 minutes of 600 tracks. For hkaQuantizedAnimation, with 12 values a track, it is 5.
- **Where:** THIRD-PARTY-NOTICES.txt **Problem:** The code adapted from HavokLib (GPL-3) is now also in src/spline/decode.rs, which the notices didn't say. New entry.
- **Where:** src/edit.rs, container_of, and src/quantized/des.rs, decode **Problem:** Two conditions had no effect and are gone.

## Found and left

- An annotation list that two animations share is written twice into a tagfile and once by C#. The port names this; the cause is in sb-havok, where an array belongs to one field. It came up in about a fifth of the random tagfiles. To see that nothing else is behind it, C# was made to give each animation its own list for 8,670 of the documents: every tagfile was then the same, byte for byte.
- A damaged quantized clip that asks for more than 2^26 values is refused. C# decodes some of them, with frames that have no data of their own (about one in 15,000 of the damaged copies).
- `samples_per_frame` has no upper limit. It is a setting of the caller, not of a file, and the application only uses 2.
- The largest clip that `encode` takes (2^25 transforms) keeps it busy for some minutes (worked out from the speed below, not measured), and up to five times as long if the tolerance isn't met. The port's document says that the caller has to check the counts.
- `SplineBlocks` and `layout::read` take up to about 60 times the size of a damaged clip's data in memory, because a track without data still has its place. It grows with the file only.
- Changes to the Rust that no test notices are of three kinds: they have no effect (such as most of `polar32`, whose result is always no rotation), they need a value that can't come up (a tie in a THREECOMP40 component), or they move one of the port's own limits a little.

## Checked and right

- Each C# class was read beside its Rust counterpart before the port's report: the decoder, the layout, the encoder, the clip writer, both quantized decoders, and the views and edits of all eight SDKs. No difference in order, types, rounding, defaults, conditions or messages beyond those named.
- Scratch comparison with C#, bit for bit, Rust built with overflow checks and with limited memory. The error ratio was the same to the last bit on this machine.

| What | How many | Differences |
|---|---|---|
| Clips to encode: up to 1,500 frames and 1,408 blocks, every setting, flips of sign, turns through 180 degrees, channels around their tolerance, 3e38, NaN and infinity | 30,500 | none |
| Spline data, four in five damaged: values at 35 times, and the layout written again | 185,000 | none |
| Delta, wavelet and hkaQuantizedAnimation clips, four in five damaged | 177,000 | 10 above the limit of 2^26 values |
| Documents of all twelve registries (big-endian packfiles and compendiums among them) with shared animations and motions, no container or two, empty entries and missing names, up to four edits each: messages, results and file, and for 35,700 of them the views | 41,800 | only the annotation lists |
| Quaternion and transform operations, with denormal and huge values | 200,000 | none |

- In one run of 150,000 quantized clips C# also refused seven hkaQuantizedAnimation clips that it decodes otherwise. The same run repeated, and smaller runs with those clips, gave no such difference, and the values were the same as in Rust. The exception wasn't kept the first time. C# asks for gigabytes on some of the damaged clips, so a lack of memory on the busy machine is likely, but not proven.
- Nothing in the Rust panicked or hung. The slowest damaged clip took 36 ms.
- About 250 single changes to the Rust. Some 80 passed all tests at first. Those that change what the crate does are caught now.
- Regenerating leaves all the earlier fixtures as they were, or only adds to them. They take 0.8 MB.
- Speed: 100 tracks of 600 frames encode in 0.44 to 0.57 s, and in 2.0 to 2.4 s in C#, with the same sizes.
- The callers named for the port (the renderer's clips, the editable clip, cutscene cameras, actors and lengths, combos, character scale) find what they use from C#, including `Animation::of` over all objects where they need the object itself.
- `Cargo.lock` gained the one entry of sb-anim, and no version changed.

## Not verified

- No clip of a game was available. What to try is in havok-anim-codec.md.
- Tested on x64 Linux only, without a type check for Windows.
- Whether the limits (2^26 and 2^25 values, blocks that may use their data twice) are above every real clip. They were chosen, not measured.
- The comparison programs are not in the repository. The crate's tests repeat a smaller version of them.
