# Check: visual-texture-codec, block compression

What the agent that checked `sb-texture`'s `src/block/` (BC1 to BC7) and its use in `src/compress.rs` reported.

## Found and fixed

- **Where:** src/block/bc6h/encode.rs, try_shape **Problem:** Smooth HDR images, such as an evening sky, were encoded worse than by DirectXTex, against what the report says. In all four skies that were tried the error was 10 to 28% higher, as signed 13 to 32%, and in 12 more of 74 cases (37 pictures, unsigned and signed) it was higher too. Where the colours of a block are only a few steps apart, both endpoints were rounded to the same number and nothing was left between them. Modes with one subset now also try such endpoints rounded away from each other. The error is now below DirectXTex's in seven of the eight sky cases and 3% above in one. Over 3,000 random blocks the squared error is on average 0.80 times DirectXTex's (before: 0.85), over 2,000 signed ones 0.64 times (before: 0.68), and blocks with more than twice its error fell from 2% to 1%. Encoding BC6H takes about 10% longer, as the speeds in the document now say. New picture `dusk` in quality.rs, which failed before.
- **Where:** tests, codec.rs **Problem:** Changing the encoders of BC1 to BC5 on purpose showed that rules for blocks with little contrast weren't tested: both limits below which the search for endpoints ends, the number of its rounds, which of two equal diagonals is taken, and alpha that is nearly but not quite 1. New fixture contrasts.txt (3 KB): digests of 86,016 blocks by DirectXTex with 0 to 15 bits of noise, from 8 and 16 bits a channel and with a sign.
- **Where:** visual-texture-codec.md **Problem:** It said that the quality of BC6H and BC7 is at least that of DirectXTex, and that every mode is tried. It is better on average but not in each block, and only the modes that suit a block are tried.

## Found and left

- About one block in ten is encoded worse than by `Bc7Use3Subsets` in BC7. In BC6H it is about one in six against DirectXTex, as signed one in ten. Of 6,500 hard BC7 blocks made at random, about 0.4% had more than twice the error, the worst a squared error of 645 against 105. Such blocks have two gradients each, and the right way to divide them isn't among the 4 that are tried. Trying 8 gives 0.04 dB more for about half as much time again.
- BC6H is still worse than DirectXTex in 8 of the 74 cases. As signed: a flat bright gradient by 11% (1.89 steps of a half float against 1.70), a sky at dusk by 8% and a rainbow by 6%, in both of which colours pass through 0, and a smooth sky by 4%. Unsigned: four, by at most 4%.
- A dark dithered gradient that DirectXTex keeps exactly has a few values off by 1 in 40 of 256 blocks (67 dB). The encoder stops when the squared error of a block is at most 8. Half transparent panels of one alpha can have it off by 1. Neither can be seen. In blocks of noise that also hold alpha 0 or 255, that alpha can be off by up to 57. Only noise in all channels does this.
- In BC6H a soft edge between very different colours can be off by several percent. In the worst block found the error was 124 steps of a half float, against 55 for DirectXTex.
- Four early returns and guards for equal endpoints in bc1.rs change no result. They are DirectXTex's and save time for flat blocks.

## Checked and right

- BC.cpp, BC.h, BC4BC5.cpp, the decoders in BC6HBC7.cpp with their tables, and the loops of DirectXTexCompress.cpp were read beside the Rust. No difference in order, casts, rounding, limits, the handling of -128, or the pixels that partial blocks repeat.
- BC1 to BC5 against DirectXTex through the C#'s own library: 18.5 million blocks encoded or decoded, bit for bit, no difference. Sizes of 1 x 1 to 19 x 19 and 256 x 128, from 14 formats with 8 to 32 bits a channel, floats with NaN, infinities, negative and huge values, and damaged blocks. BC6H and BC7: 5.9 million more random blocks of all modes, reserved ones too, with long runs of equal bits. No difference.
- BC7 on 42 pictures that the porter didn't use, 64 x 64: thin lines in full colours, 1-pixel patterns and dithering, dark, bright and rainbow gradients, text (also with coloured edges, shadows and on photos), cut-out and soft alpha, flat areas of many colours, channels that hold separate masks, stars. Mean PSNR over RGBA: `Bc7Quick` 37.96 dB, `Bc7Use3Subsets` 43.93, ours 46.87. Over all channels only the dithered gradient and the half transparent panels above are worse than with `Bc7Use3Subsets`. Seen side by side with the differences enlarged, ours looks the same or better everywhere.
- BC6H on 37 of these in HDR: geometric mean of the errors 0.87 times DirectXTex's, as signed 0.79 times. The cases that are worse are listed above.
- 1.2 million odd BC7 blocks and as many of BC6H in each kind, built with overflow checks: no panic, results finite, alpha exact where it is 0 or 255 throughout, blocks of one colour exact. Every half float is exact as a single colour, with either sign. The slowest kinds of block take two to three times the average, so no input takes unusually long.
- The same bytes for 1, 2, 3, 4 and 13 threads, unoptimised and optimised, and built with AVX-512 and FMA, over 294 images. Nothing in the crate asks which processor it runs on.
- 98 single changes to the Rust, one at a time. What the tests don't notice now changes no result or only the time. Those that cost BC6H and BC7 about 0.1 dB or less are noticed only by the digests of `the_same_is_encoded_everywhere`.
- The callers of the C# need `compress` and `decompress` through `encode`, `patch` and `decode_dds`. All formats of `TextureFormats.Choices` that are made of blocks work there. Cargo.lock only gained entries.
- Speeds on one core, optimised, for the 42 pictures: BC7 23 to 29 microseconds a block, BC6H 14, as signed 17, up to twice that while others used the machine. The porter's are of the same order.
- Generating again leaves all other fixtures as they were.

## Not verified

- DirectXTex's shader, Windows, ARM and real textures, as in the report.
- The comparison program isn't in the repository. The tests hold a smaller version of it.
