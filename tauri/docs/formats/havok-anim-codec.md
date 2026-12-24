# Port: havok-anim-codec

Havok animation clips: read them, play them, encode new ones and put them into a document. Crate `sb-anim`, which depends on
`sb-havok` and `sb-io` only, and calculates with `sb_io::numerics`. Reference data: `parity-app/Generators/HavokAnimCodec.cs`.

## Ported

| C# | Rust |
|---|---|
| `SplineCompressedAnimation.cs`, adapted from HavokLib (GPL-3, notice kept) | `spline::SplineBlocks` |
| `SplineCompressedLayout.cs` | `spline::layout` |
| `SplineCompressedEncoder.cs` | `spline::encode` |
| `HavokClipWriter.cs` | `replace_clip` |
| `NewBlendableTransform.cs`, `HavokQsTransform`, `HavokTransformData` | `QsTransform` |
| `QuantizedAnimation.cs` (Demon's Souls), `QuantizedAnimation2014.cs` | `quantized::{des, hk2014}` |
| `Animation.cs` of `Havok.Shared` and of the eight SDKs | `views` |
| `AnimationEdits.cs` of the six SDKs that have it | `edit` |

Left out, because nothing in the application uses it: the `Encode` overload that takes arrays, and where a block's reading ended
(`ReadTransformEnd`, `ReadFloatEnd`).

## API

```rust
// Reading. A view borrows from the document's objects, and `of` gives None for an object of another class.
views::{skeletons, bindings, animations, reference_frames}(&document.objects)  // in file order
Skeleton::of(objects, id), Binding::of, ReferenceFrame::of
Animation::of(objects, id) -> Option<Animation>   // Spline(..) | Interleaved(..) | Quantized(..)

// Playing. Times are frames from the block's start: block = frame / (max_frames_per_block - 1), at most the last one.
let blocks = SplineBlocks::read(&spline, document.info.big_endian)?;
blocks.transform_track(block, track) -> Option<&TransformTrack>   // .sample(frame) -> QsTransform
blocks.float_track(block, track) -> Option<&FloatTrack>           // .value(frame) -> Option<f32>
quantized.decode(|track| reference_pose) -> Result<Poses>         // every frame at once
QsTransform::lerp(weight, &a, &b), .matrix(), .scale_matrix()

// Writing
replace_clip(&mut document, Some("cam0010"), ClipShape { frame_count, track_count, float_count, frame_duration },
    |track, frame| transform, |track, frame| value, ClipOptions { format, settings, reference_frame })?;
edit::{writes_spline, writes_interleaved, container_bindings, replace_animation, add_skeleton_binding, set_track_names}
layout::read(&spline)?, layout::write(&blocks)?   // the stored values, to change some and keep the rest
```

- After an edit the four functions of `views` also give what is new and what nothing refers to any more. C#'s `ObjectsOf` gives the
  objects as they were read. `container_bindings` gives the bindings as they are.
- Playing doesn't allocate. A part of a damaged clip that has no value at a time is NaN. Some of the games' own clips have NaN too,
  so the renderer has to replace it, as `HavokSplineClip.Sample` does.
- The samplers are `FnMut`: called block by block, track by track, with the time going up. Everything is sampled again with
  shorter blocks if the tolerance isn't met.
- `frame_count` and `track_count` may come from a damaged file. `encode` and `replace_clip` refuse more than 2^25 transforms, but
  below that every frame of every track is sampled, so whoever encodes has to check them against what the clip holds.
- Names given to `add_skeleton_binding` and `set_track_names` are `Arc<str>`. Pass the same one for a bone and its track, and the
  file has it once, as from C#.

## C# bugs

- **POLAR32 rotations** (`ReadQuatPOLAR32`): the radius' bits are taken for those of a float instead of being converted, as HavokLib
  does. Every such rotation decodes as none. Kept; no clip of the games is known to have them.
- **Havok 5.1 bindings** (46 Demon's Souls clips): the list is called `animationTrackToBoneIndices` there. The view reads the other field,
  which is empty, so tracks are taken to be in bone order and `ReplaceClip` doesn't check their number. Kept.
- **Demon's Souls floats**: float tracks and slots are stored, but not shown by the views. Kept.
- **`FindKnotSpan`** never returns if the knots of a damaged clip aren't in order, and playback then hangs. NaN here.
- **Counts of damaged clips** are trusted: a few changed bytes can ask for gigabytes. See the limits below.
- **`SplineCompressedLayout.Write`** cuts the number of control points to 16 bits. An error here.

## Deliberate differences

- Limits, each with an error that says so: a quantized clip has at most 2^26 values, the blocks of a spline clip may use the same data
  twice but not more, and those of a wavelet clip four times. A new clip has at most 2^25 transforms and floats
  (frames times tracks). What `replace_animation` stores is at most 4 GB for a spline and 2 GB interleaved.
- An annotation list belongs to one animation in `sb-havok`. If the old animation stays in the file because something else points at it,
  C# writes the list once into a tagfile and here each animation has its own. The content is the same.
- `layout::write` refuses a static rotation that doesn't have exactly one stored value. C# writes the first one, whatever its size.
- `replace_animation` with a kind of clip the file can't hold gives the clip writer's message, not one with a C# class name. Through
  `replace_clip` the messages are the same, without .NET's "(Parameter 'x')".
- Poses and floats of a quantized clip are decoded in one call.

## Verified

- Bit for bit against C# in the fixtures: 100 encoded clips (bytes and all numbers; the error ratio to 1e-12, because it comes from an
  arc tangent), 40 spline clips of random content in both byte orders (POLAR32, THREECOMP40 and 48, uncompressed, 8 and 16 bits,
  degrees 0 to 4) and 19 with one odd thing each, 32 delta, wavelet and hkaQuantizedAnimation clips, and 1,800 damaged copies.
- Bytes of the written file: 18 edits of a file of each of the twelve games' registries and of one with a compendium, and 10 edits of
  six files whose parts are shared (two containers, animations that several bindings use, bindings with the same name or none).
- Once, with far more random clips, documents and damaged copies: [havok-anim-codec-check.md](havok-anim-codec-check.md). No difference
  but the limits and the annotation lists above.
- 100 tracks of 600 frames encode in 0.3 to 0.5 s (C#: 1.6 to 2.5 s). Reading is 5 times as fast, playing 4 to 6 times.

## Not verified

- Clips of the games themselves: there are none on the machine this was written on. Worth a look: a Dark Souls 3 or Elden Ring character
  playing, a Sekiro cutscene, a Demon's Souls character, and an edited cutscene camera in the game.
- Windows. Only the error ratio depends on the system's mathematics.
