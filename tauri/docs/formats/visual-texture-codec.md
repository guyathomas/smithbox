# Port: visual-texture-codec

Crate `sb-texture`: reads, converts, compresses, edits and exports textures. No .NET, no native library.

## Ported

- DirectXTex (2.0.6, the paths without WIC): DDS files read and written with all old formats, `Convert`, `Compress` of BC1
  to BC5, `Decompress` of BC1 to BC7, `Resize`, `GenerateMipMaps`, pitches and facts about formats.
- `Texture Viewer/Utils`: TextureEncoder, TextureCellPatcher, DdsDecoder, TextureFormats and TexUtils (export, info).
- The bicubic scaling of ImageSharp, after its source (Six Labors Split License, which is in the notices).
- Image files are read and written with the `image` crate. TGA is read by code of our own, since `image` drops 1-bit alpha,
  and TIFF is prepared for it: `image` knows no palettes, and drops alpha that isn't called so.
- BC6H and BC7 have encoders of our own, see below.

Not ported: the BC7 encoder on the graphics card (the BC7 arm of `compress` is the one place for it) and the Pfim fallback.

## API

Functions take and return bytes or an `Image` (format, size, pixels). They know nothing of projects, and don't write files.

```rust
let image = sb_texture::decode_dds(&dds)?;              // RGBA8, sRGB if the texture is; pixels() for the interface
let image = sb_texture::decode_image_file(&png)?;       // PNG, TGA, TIFF, BMP, JPEG, WEBP, told by content
let request = EncodeRequest { format, header: HeaderStyle::Legacy, four_cc: None, mip_levels: 0, size: None };
let made = sb_texture::encode(&file, ".png", &request)?; // or encode_image(image, &request); 0 levels means all
// EncodedTexture { dds, width, height, mip_levels, format, passed_through }
let cell = CellPatch { name, x, y, width, height, image: CellImage::Pixels(icon) }; // or CellImage::File
let sheet = sb_texture::patch(&dds, &[cell])?;          // all blocks outside of the cells keep their bytes
let sheet = sb_texture::grow(&dds, width, height)?;     // the new part is empty
let file = sb_texture::export(&dds, ExportFormat::Png)?; // ExportFormat::ALL and extension() for menus
```

- For TPF files: `get_dds_bytes`, `get_info`, `suggest_format_byte(game, tpf, format, exclude)`, `is_editable`,
  `with_game_four_cc`. For lists: `CHOICES`, `format_label`. For files to import: `is_image_file`, `IMAGE_EXTENSIONS`.
- `Image::crop` cuts a cell out of a sheet, for `CellImage::Pixels`.
- Lower down: `dds::Texture`, `convert`, `compress`, `decompress`, `resize`, `generate_mipmaps`, `compute_pitch`,
  `bits_per_pixel`, `full_mip_chain`, `make_srgb`.
- Errors of whole operations are `TextureError` with the C#'s texts, those of the lower level `CodecError` with the
  HRESULT DirectXTex gives. In damaged files with several faults, another one may be reported.
- Work is spread over all cores with rayon. Results don't depend on their number. Call it off the interface's thread.

## How exact it is

Everything is the same to the byte as DirectXTex, ImageSharp and the C# on Linux, over tens of thousands of random
cases, but for:

- **sRGB in floating point:** `pow` differs by a last bit between C libraries, so the tests allow 3e-7 for such results.
  With 8 bits a channel nothing changed when `pow` was shaken by two such steps.
- **Files of image formats that leave a choice:** JPEG is up to 2 of 255 off, on average 0.32. With colours stored at a lower
  resolution (4:2:0 and 4:2:2) up to 140 at hard edges, on average 7, as ImageSharp repeats them and `image` interpolates.
  CMYK 1. YCCK up to 99 in strong colours, which ImageSharp doesn't limit before it darkens them. Bitmaps with 10 bits a
  channel or 16 a pixel: 1.
- **NaN** loses its payload bits.
- **Encoded BC6H and BC7:** the bytes differ, the quality is better on average, though not in every block. Headers, sizes,
  mipmaps before encoding, which blocks a patch changes and everything about growing are the same.

## C# bugs

- Cells can't be replaced in R8G8B8A8 sheets ("Failed to decode the sheet (0x80070057)"): DirectXTex doesn't convert a
  format to itself. Here it works.
- In R8G8_B8G8, G8R8_G8B8 and YUY2 two pixels share four bytes. The C# writes cells to the wrong place or throws. Here
  whole pairs are written.
- Old DDS files whose pixels are changed on reading (16 or 24 bits expanded, A2R10G10B10 with swapped colours, UYVY,
  palettes): the C# writes pixels of the new kind into the old file. Here `patch` and `grow` refuse them with a message.
  The same for `grow` with planar video formats.
- A cell far larger than its sheet is scaled as a whole and can take all memory; far away cells overflow. Here only the
  visible part is made, with the same pixels.
- DirectXTex reads memory it never set for mipmaps of images 1 pixel high with more than 1 column. Here the row itself
  is used.
- SoulsFormats' enum has P208, V208, V408 and FORCE_UINT as 116 to 119, where DXGI has other formats (its P208 is 130).
  Labels here are "DXGI 116" and so on.
- ImageSharp leaves pixels unset in interlaced PNG files 1 pixel wide. It misreads some rare files that are read rightly
  here: PNG with one transparent colour of 16 bits a channel, bitmaps with 4 bits a channel, TGA with a palette of 15 bits
  or with grey and an unused byte, TIFF whose channels lie apart with a predictor or in floating point.

Kept as it is: cells outside of the sheet but close to it still encode blocks of the smallest mip levels anew.

## Deliberate differences

- Images, resizing and growing are limited to 16384 pixels a side, as Direct3D is.
- WEBP files are written without loss (C#: with loss, quality 75), as `image` can't do otherwise. They are larger but exact.
- JPEG files keep all colours (4:4:4, C#: 4:2:0), also quality 75. They come nearer to the original.
- BMP, TGA and TIFF exports have no alpha, as in the C#: ImageSharp's defaults drop it.
- Not read, though ImageSharp does: GIF, QOI and other kinds that the file dialogs don't offer. Bitmaps of OS/2 with a
  header of 64 bytes. TIFF with grey or a palette of 4 bits, with 1 bit and a predictor, with 32 bits for grey or whole numbers,
  with tiles and channels apart, with fax compression, some with JPEG inside, and BigTIFF. Files that end too early, of
  which ImageSharp often gives the first part. ImageSharp's own error texts are not repeated.
- A bitmap with 32 bits a pixel whose fourth byte is always 0 is opaque. ImageSharp says so too, but not if the header is
  longer than usual. A mask for alpha in a bitmap with 16 bits is followed; ImageSharp ignores it.
- DDS files in expanded old formats with NVIDIA's sRGB flag are read. DirectXTex refuses them (0x80004005).
- `generate_mipmaps` with 1 level gives the image back; DirectXTex calls it an error. The C# never asks for it.
- `suggest_format_byte` leaves a texture out by its index instead of by reference.
- Images with more than 8 bits a channel are rounded to 8 before they are encoded as BC7.
- `encode_image` and `CellImage::Pixels` are new, so that callers with pixels needn't go through a PNG file.

## BC6H and BC7

**Decoding** gives the same bits as DirectXTex for 2.9 million random blocks: 65,536 of every mode, reserved ones and BC6H as
signed and unsigned included. The tests hold 4,096 of each mode by digest.

**Encoding** has no bytes to match: the C# uses DirectXTex's shader on the graphics card, or its quick mode elsewhere. Here a
line is fitted to the pixels of a block, in the modes that suit it and for the 4 most promising ways to divide it. The
endpoints are improved twice for the indices found, and the best result is kept. BC6H also tries endpoints that are rounded
away from each other, without which smooth skies would be worse than DirectXTex's.

- Blocks of one colour are always exact, in BC6H too. DirectXTex is off by 1 in some.
- Errors of alpha where it is 0 or 255 count 16 times as much. In a block that is opaque or clear throughout it is exact.
- In BC6H, NaN becomes 0, what is too large the highest number (65504). Without a sign, what is negative becomes 0.
- The encoders only add, multiply, divide and take roots, which are rounded alike everywhere, and don't look at the
  processor. A test holds digests of what they write. They were equal unoptimised, optimised, with AVX-512 and FMA, and for
  1 and 4 threads.
- The crate `block_compression` (Intel's encoder in Rust) takes longer for less quality, leaves some opaque pixels at alpha
  254, fails on opposite colours in a block (27 dB with alpha_fast) and has no signed BC6H. So it isn't used.

BC7, 27 images of 64 x 64 pixels made from code, one core:

| Encoder | Mean PSNR over RGBA | Microseconds a block |
|---|---|---|
| DirectXTex `Bc7Quick` | 40.44 dB | 300 to 2,800 |
| DirectXTex `Bc7Use3Subsets` (as the shader) | 44.13 dB | 18,000 to 80,000 |
| `block_compression`, alpha_fast / basic / slow (25 images) | 44.34 / 45.88 / 46.01 dB | 77 / 147 / 477 |
| the same with special cases handled around it | 46.25 dB | 44 to 54 |
| **ours** | **46.59 dB** | **24 to 28** |

Searching twice as long gave only 0.1 dB more. Some of the images, colour / alpha in dB:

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

BC6H, root of the mean squared error in steps of a half float:

| Image | DirectXTex | ours | DirectXTex, signed | ours, signed |
|---|---|---|---|---|
| sky with sun | 16.7 | 13.8 | 17.2 | 14.2 |
| photo | 12.1 | 11.8 | 12.5 | 12.2 |
| lights | 67.3 | 53.9 | 68.7 | 54.2 |
| evening sky, very smooth | 1.50 | 1.14 | 2.33 | 2.25 |
| random | 1613 | 1295 | 1749 | 1299 |
| positive and negative | 637 | 503 | 1221 | 953 |

20,000 random sheets and cells were also encoded and patched in both, 2,600 of them to BC6H or BC7. In BC7 the sum of the
squared errors is a quarter of that of the C# without a graphics card, and one patch was slightly worse. In BC6H the error of
a block is a third lower on average (geometric mean), and about one block in six is worse.

## Speeds

4096 x 2048, optimised build, 4 cores that others used too, in milliseconds, the best of some runs:

| | BC1 | BC2 | BC3 | BC4 | BC5 | BC6H | BC7 | RGBA8 |
|---|---|---|---|---|---|---|---|---|
| Compress | 25 | 96 | 80 | 58 | 86 | 3,600 | 4,300 | |
| Decode a DDS file | 14 | 40 | 20 | 38 | 17 | 58 | 30 | 13 |
| Encode with all mip levels | 58 | | 133 | 185 | 141 | 6,100 | 6,200 | 49 |
| Replace a cell of 160 x 160 | 29 | | 37 | | 42 | | 95 | |
| Replace a cell that fills the sheet | 139 | | 164 | 149 | 158 | | | 140 |
| Grow to 4096 x 4096 | 3 | | 5 | 6 | 5 | 8 | 6 | 98 |

- BC7 and BC6H took up to twice as long while others used the cores. On one core BC7 takes 13 to 17 s. Signed BC6H takes
  4,400 to compress and 74 to decode.
- The times to compress and encode to BC6H were taken without the second way to round endpoints, which adds about 10%.
- BC3 sRGB takes 473 to encode and 334 to patch. Mip levels alone take 28, in sRGB 148.
- Writing and reading files: PNG 330 / 100, BMP 40 / 43, TGA 89 / 27, TIFF 17 / 33, JPEG 255 / 60, WEBP 106 / 164.

## Damaged files

Sizes and counts are checked against the file before memory is taken. Many millions of damaged DDS files, image files and
extreme cells ran without a panic (built with overflow checks). The slowest take a second: files that claim 16384 pixels a
side, or sheets that grow to that. The `tiff` crate panics for some damaged files, which `tiff.rs` refuses before.

## Not verified

- Windows: there the C# scales some formats through WIC, so its mipmaps and resized images may differ from these, which
  are those of Linux. The crate itself was only built and tested on Linux on x86-64.
- Textures from real games and the application's windows. All fixtures and images are made from code.
- DirectXTex's shader: `Bc7Use3Subsets` on the processor, which has the same algorithm, stands in for it.

## Tests

`tests/texture_codec/` with 36 fixture files (1.3 MB) from `parity-app/Generators/VisualTextureCodec.cs`
(`-p:Only=VisualTextureCodec`, class `VisualTextureCodecFixtures`), the same on every run. BC6H and BC7: `bc6h_bc7.rs`
compares with the C#, `quality.rs` holds the encoders to their quality.
