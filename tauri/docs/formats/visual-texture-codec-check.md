# Check: visual-texture-codec

What the agent that checked it reported. The block codecs in src/block were checked by another agent.

## Found and fixed

- **Where:** crates/sb-texture/src/files.rs, decode_image_file **Problem:** A TIFF file with tiles and its channels apart made the `tiff` crate panic. ImageSharp reads such files, so a user could have picked a good one. It is refused with a message now (new file src/tiff.rs). Test: tiff_files_have_tiles_or_their_channels_apart.
- **Where:** the same **Problem:** A damaged TIFF that claims billions of rows made the `tiff` crate overflow, which panics in builds with overflow checks, as in development. The size is checked before. Test: a_tiff_file_with_an_absurd_size_is_refused.
- **Where:** the same **Problem:** TIFF colours that are multiplied by their alpha were taken as they are, so half transparent pixels came out too dark. They are divided by it now, as in ImageSharp. Fixtures: tiff_premultiplied8, 16 and 32.
- **Where:** the same **Problem:** The fourth channel of a TIFF was dropped if the file doesn't say that it is alpha, as many programs write it. ImageSharp takes it for alpha, and so does Rust now. Fixtures: tiff_unknown8, tiff_unknown16, tiff_odd8.
- **Where:** the same **Problem:** TIFF with a palette wasn't read, though the task asks for every kind of colour. Palettes of 8 bits a pixel are read now, with colours of 16 bits or, as some programs write, 8. Fixtures: tiff_palette255, tiff_palette65535. Test: the_palette_of_a_tiff_file_needs_256_colours.
- **Where:** src/files.rs **Problem:** The list of extensions for file dialogs (FileDialogFilters in C#, which the import and the icon tool use) could not be reached from outside. It is public now, as IMAGE_EXTENSIONS.
- **Where:** src/image.rs, crop **Problem:** The import copies cells from one sheet to another, but nothing public could cut a cell out. `crop` is public now, for RGBA images, and gives an error for a part outside of the image, where it would have panicked. Test: a_part_of_an_image_can_be_cut_out.
- **Where:** src/convert/store.rs, src/resize.rs, src/resample.rs, src/encode.rs, src/targa.rs **Problem:** Seven conditions did nothing, because what follows them has the same result or because the case can't come up. They are gone, for example the function that limited a float before it became a whole number, which the conversion does by itself.
- **Where:** tests **Problem:** Changing the Rust on purpose showed 48 places that no test noticed. Each has one now. Most are new cases in the fixtures: what a changed header says if it can still be read, instead of only that it can, numbers at the ends of what a format holds or halfway between two, old headers with careless masks, files that end right after the header, formats with a single bit of alpha, sizes of which only one side is halved. The rest are tests in Rust: textures whose images don't fit their description, all planar formats in `grow`, TGA files that aren't any, the quality of JPEG.
- **Where:** docs/formats/visual-texture-codec.md **Problem:** YCCK in JPEG was said to be off by up to 21 and colours at a lower resolution by up to 74. With more pictures it is 99 and 140. The first isn't an error of rounding: ImageSharp doesn't limit strong colours before it darkens them. Damaged files were said to take 0.2 s at most; those that claim 16384 pixels a side take one to two. What isn't read of TIFF and BMP is listed in full now, and more of ImageSharp's faults.

## Found and left

- TIFF that ImageSharp reads and Rust refuses: grey or a palette of 4 bits, 1 bit with a predictor, 32 bits for grey or for whole numbers, tiles with the channels apart, fax compression, some with JPEG inside, and BigTIFF. The `image` and `tiff` crates can't. Also bitmaps of OS/2 with a header of 64 bytes, and files that end too early, of which ImageSharp often gives the first part.
- Where alpha is 0, colours of a scaled cell may be 255 instead of 0. Rounding leaves alpha a tiny bit above 0 there, and the colours divided by it are too large for the processor's conversion that ImageSharp uses. 3 of 47,000 images, all invisible.
- Compressing whole numbers (UINT and SINT formats) above 1 to BC1, BC2 or BC3 gives other blocks than DirectXTex, which converts floats that are too large in a way that C++ leaves open. Nothing in the application asks for it.
- A size to scale to with one side 0 counts as none, as the C# does for images. For a DDS file that is already right the C# is stricter if only the height is 0: it encodes the file anew, where Rust keeps it. No caller gives such a size.
- A DDS header with "DX10" as its FourCC, but without the flag that says it has one, is read by its masks, as DirectXTex does. The C#'s `Patch` and `Grow` look only at the four letters and write 20 bytes too late.
- ImageSharp's tolerance for numbers that are nearly whole was ported, but made no difference in 7,487 images of random sizes.
- A sheet of a few hundred bytes can be grown to 16384 x 16384. In a format with 16 bytes a pixel that takes over 4 GB. The size comes from the caller, not from the file.

## Checked and right

- Each C# file, and the parts of DirectXTex and ImageSharp behind them, was read beside its Rust counterpart: order, types, rounding, padding, limits, conditions, codes and messages.
- Scratch comparison with the C#, by random inputs of kinds that the fixtures don't have, with 5 seeds for each of the first four. The Rust was built with overflow checks. All equal but for what is listed here and in the document:
  - 50,000 conversions between all pairs of plain formats, with infinities, NaN and the smallest numbers in floating point.
  - 38,000 images scaled or with mipmaps, in all formats.
  - 260,000 DDS headers, random or damaged: codes, all that the header says, pixels.
  - 19,000 images to blocks and back.
  - 12,000 encodes, 12,000 patches, 8,000 growths, 7,800 decodes with random formats, headers, sizes and cells.
  - 47,000 images scaled as ImageSharp does, 40,000 of them faint.
  - 35,000 image files: 3,000 written by ImageSharp with random settings, 12,000 made by hand in kinds that it doesn't write, 20,000 of both damaged.
  - 6,000 labels, descriptions of textures and format bytes.
- 39 million damaged image files and 2.6 million damaged DDS files through decoding, encoding, patching, growing and export: no panic after the fixes. The slowest took 1.8 s, for sheets that grow to 16384 pixels a side and for a JPEG that claims this size.
- 181 single changes to the Rust. 106 were caught at first. Of the others 48 are caught now, 7 were in the conditions that are gone, and 20 have no visible effect: a second check gives the same result, the case can't come up, only speed changes, or the difference is lost when the result is rounded.
- What the callers named in the task need is there: import, export, effects, colour shift, the port of Switch 2 textures, and the MCP tools.
- The document's C# bugs and deliberate differences hold against the source and in the comparisons.
- Cargo.lock only has new entries against 2f51fd7b, and no version changed. The notices name every new crate with the license it states. The generator gives the same fixtures on every run.

## Not verified

- Windows, where the C# scales some formats through WIC and pow may differ, macOS, and ARM. Tested on x64 Linux only.
- Real game textures, and files from real image programs. All were made from code.
- The speeds in the document. The machine was too busy for other numbers than rough ones.
- The comparison programs are not in the repository. The fixtures repeat a smaller version of them.
