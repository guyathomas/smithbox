# Port: visual-texture-codec

Crate `sb-texture`: reads, converts, compresses, edits and exports textures. No .NET, no native library.

## Ported

- DirectXTex (2.0.6, the paths without WIC): DDS files read and written with all old formats, `Convert`, `Compress` and
  `Decompress` of BC1 to BC5, `Resize`, `GenerateMipMaps`, pitches and facts about formats.
- `Texture Viewer/Utils`: TextureEncoder, TextureCellPatcher, DdsDecoder, TextureFormats and TexUtils (export, info).
- The bicubic scaling of ImageSharp, after its source (Six Labors Split License, which is in the notices).
- Image files are read and written with the `image` crate. TGA is read by code of our own, since `image` drops 1-bit alpha.

Not ported: the graphics card encoder (`encode_bc7` in `compress.rs` is the one place for it) and the Pfim fallback.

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
  `with_game_four_cc`. For lists: `CHOICES`, `format_label`, `is_image_file`.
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
  resolution up to 74 at hard edges, on average 7, as ImageSharp repeats them and `image` interpolates. CMYK 1, YCCK 21.
  Bitmaps with 16 bits a pixel: 1.
- **NaN** loses its payload bits.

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
- ImageSharp leaves pixels unset in interlaced PNG files 1 pixel wide.

Kept as it is: cells outside of the sheet but close to it still encode blocks of the smallest mip levels anew.

## Deliberate differences

- Images, resizing and growing are limited to 16384 pixels a side, as Direct3D is.
- WEBP files are written without loss (C#: with loss, quality 75), as `image` can't do otherwise. They are larger but exact.
- JPEG files keep all colours (4:4:4, C#: 4:2:0), also quality 75. They come nearer to the original.
- BMP, TGA and TIFF exports have no alpha, as in the C#: ImageSharp's defaults drop it.
- Not read, though ImageSharp does: GIF, QOI and other kinds that the file dialogs don't offer, TIFF with a palette, some
  1-bit TIFF and some with grey JPEG inside. ImageSharp's own error texts are not repeated.
- DDS files in expanded old formats with NVIDIA's sRGB flag are read. DirectXTex refuses them (0x80004005).
- `generate_mipmaps` with 1 level gives the image back; DirectXTex calls it an error. The C# never asks for it.
- `suggest_format_byte` leaves a texture out by its index instead of by reference.
- `encode_image` and `CellImage::Pixels` are new, so that callers with pixels needn't go through a PNG file.

## Speeds

4096 x 2048, 4 cores that others used too, in milliseconds:

| | BC1 | BC2 | BC3 | BC4 | BC5 | RGBA8 |
|---|---|---|---|---|---|---|
| Compress | 43 | 96 | 118 | 58 | 123 | |
| Decode a DDS file | 33 | 40 | 35 | 38 | 59 | 13 |
| Encode with all mip levels | 133 | | 270 | 185 | 343 | 49 |
| Replace a cell that fills the sheet | 139 | | 164 | 149 | 158 | 140 |
| Grow to 4096 x 4096 | 6 | | 13 | 6 | 10 | 98 |

- BC3 sRGB takes 473 to encode and 334 to patch. Mip levels alone take 28, in sRGB 148.
- Writing and reading files: PNG 330 / 100, BMP 40 / 43, TGA 89 / 27, TIFF 17 / 33, JPEG 255 / 60, WEBP 106 / 164.

## Damaged files

Sizes and counts are checked against the file before memory is taken. 2.2 million damaged DDS files, image files and extreme
cells ran without a panic, the slowest in 42 ms (built with overflow checks).

## Not verified

- Windows: there the C# scales some formats through WIC, so its mipmaps and resized images may differ from these, which
  are those of Linux. The crate itself was only built and tested on Linux on x86-64.
- Textures from real games and the application's windows. All fixtures are made by the generator.

## Tests

`tests/texture_codec/` with fixtures from `parity-app/Generators/VisualTextureCodec.cs`
(`-p:Only=VisualTextureCodec`, class `VisualTextureCodecFixtures`), 1 MB, the same on every run.

## BC6H and BC7

The tests of these formats are in `bc6h_bc7.rs`. Images with more than 8 bits a channel are rounded to 8 before BC7.
