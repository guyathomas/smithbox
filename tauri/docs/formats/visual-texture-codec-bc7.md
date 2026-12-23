# BC6H and BC7

`sb-texture`, `src/block/bc7.rs` and `bc6h.rs`. `decode` takes a block, `encode` any number of them, on all cores.

## Decoding

A port of `D3DXDecodeBC7` and `D3DXDecodeBC6HU/S` from DirectXTex. It gives the same bits for 2.9 million random blocks of
every mode (65,536 each; BC6H as signed and unsigned), reserved modes included. The tests hold 4,096 of each mode by digest.
A block takes 45 to 65 ns (BC7) or about 200 ns (BC6H) on one core, so a 4096 x 2048 sheet takes 0.05 s or 0.18 s.

## Encoding

Both encoders are our own. C# uses DirectXTex's shader on the graphics card, or its quick mode elsewhere, so there are no
bytes to match. A block gets a line fitted to its pixels, in every mode and for the 4 most promising ways to divide it. The
endpoints are improved twice for the indices found, and the best result is kept. Special care is taken of:

- blocks of one colour: always exact, in BC6H too. DirectXTex is off by 1 in some;
- alpha: errors where it is 0 or 255 count 16 times as much. In a block that is opaque or transparent throughout it is exact.

The crate `block_compression` (Intel's encoder in Rust) also passes for BC7 with work around it, but it needs more time for
less quality. By itself it leaves some opaque pixels at alpha 254 and fails on opposite colours in a block (27 dB with
alpha_fast), and it has no signed BC6H. So the dependency is gone.

### BC7: 27 images of 64 x 64 pixels made from code

| Encoder | mean PSNR over RGBA | microseconds a block, one core |
|---|---|---|
| DirectXTex `Bc7Quick` | 40.44 dB | 300 to 2,800 |
| DirectXTex `Bc7Use3Subsets` (as the shader) | 44.13 dB | 18,000 to 80,000 |
| `block_compression`, alpha_fast / basic / slow (25 images) | 44.34 / 45.88 / 46.01 dB | 77 / 147 / 477 |
| the same with special cases handled around it | 46.25 dB | 44 to 54 |
| **ours** | **46.59 dB** | **24 to 28** |

A batch of 4096 x 2048 pixels (524,288 blocks) takes 4.2 to 6.5 s on 4 cores and 13 to 17 s on one, with other work on the
machine. So a processor reaches the shader's quality in reasonable time. Searching twice as long gave only 0.1 dB more.
Some of the images, colour / alpha in dB:

| Image | `Bc7Quick` | `Bc7Use3Subsets` | ours |
|---|---|---|---|
| icon | 34.8 / 32.6 | 39.5 / 37.5 | 42.2 / 41.5 |
| white text, white around it | exact / 37.8 | exact / 37.8 | 51.7 / 42.3 |
| light text, black around it | 26.1 / 16.4 | 46.6 / 30.4 | 43.9 / 35.9 |
| gradient | 39.7 / 51.6 | 45.3 / exact | 45.9 / exact |
| photo | 43.2 / 51.0 | 47.9 / 57.3 | 48.4 / exact |
| normal map | 31.0 / 50.6 | 35.6 / exact | 38.3 / exact |
| skin | 51.7 / 51.4 | 52.1 / 67.2 | 53.0 / exact |
| cut-out leaves | 37.9 / 53.8 | 46.6 / 60.5 | 47.1 / exact |
| pixel art | 18.9 / 16.3 | 23.3 / 20.6 | 25.2 / exact |
| random colours | 14.0 / 50.6 | 17.7 / 46.7 | 18.4 / exact |

Colour is lower than DirectXTex's only for these two texts, where alpha is higher in return, and by 0.01 dB for a grey image.
Opaque images stay at 255 everywhere (`Bc7Use3Subsets` leaves up to 491 of 4,096 pixels at 254). Where opaque or clear pixels
share a block with others, few are off: in the white text 28 of 4,096, by 1 (DirectXTex: 2,759, by up to 26). In no image is
one off by more than 4, but for random colours with random alpha: 14, by up to 24 (DirectXTex: 26, by up to 111).

### BC6H: root of the mean squared error, in steps of a half float

| Image | DirectXTex | ours | DirectXTex, signed | ours, signed |
|---|---|---|---|---|
| sky with sun | 16.7 | 13.8 | 17.2 | 14.2 |
| photo | 12.1 | 11.8 | 12.5 | 12.2 |
| lights | 67.3 | 53.9 | 68.7 | 54.2 |
| random | 1613 | 1295 | 1749 | 1299 |
| positive and negative | 637 | 503 | 1221 | 953 |

Ours takes about 20 microseconds a block (4 to 5 s for the sheet), DirectXTex 2,600 to 31,000, and `block_compression` 13 to
290 for about the same error. NaN becomes 0, and what is too large the highest number.

### The same everywhere

The encoders only add, multiply, divide and take roots, which are rounded alike everywhere, and don't look at the
processor. A test holds digests of what they write. They were equal unoptimised, optimised and with AVX-512 and
FMA allowed, for 1 and 4 threads and for batches of 7 and 777 blocks.

## Not verified

- The shader itself: `Bc7Use3Subsets` on the processor, which has the same algorithm, stands in for it.
- Textures from a game. All images were made from code.
- Windows and ARM. The digests in the tests will tell.
