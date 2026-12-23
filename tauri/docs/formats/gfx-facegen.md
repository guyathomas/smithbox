# Port: gfx-facegen

What the agent that wrote it reported.

## Crate

sb-gfx and sb-facegen, in tauri/crates

## Ported

- GFX (sb-gfx): header; GFX/CFX/FWS/CWS with zlib; padding and trailing bytes; root and sprite timelines; every tag code, raw when it has no type
- GFX typed tags: PlaceObject2/3 with all optional fields and all 8 filters, RemoveObject2, DefineSprite, DefineEditText, DefineShape 1-4 (header typed, records raw), DefineExternalImage2, FrameLabel. A typed tag that would not re-encode to the same bytes stays raw and is listed in typed_fallbacks
- GFX helpers: Rect/Matrix/ColorTransform, to/from Matrix3x2, translate, first fill of a shape, all_tags, characters, to_bytes/set_bytes for undo, display names
- FaceGen (sb-facegen): EGM with apply and delta, EGT, CTL with all races, morphs and densities, TRI with no, per-vertex and per-face UVs, labels and morphs; all in both byte orders
- F2TR (sb-facegen): versions 1 and 4, both byte orders, extra data and groups
- Generators parity/Generators/GfxFixtures.cs and FaceGenFixtures.cs. A second run gave the same fixtures

## Not ported

- **Item:** DRB **Reason:** Nothing in src/Smithbox.Program uses it, and map-visual.md lists it as a format with no user.
- **Item:** SetBytes on a DefineSprite **Reason:** C# refuses it too; Rust returns an error.
- **Item:** DCX around the files (SoulsFile.Compression) **Reason:** Belongs to sb-containers, as for the other formats.

## C# bugs

- **Where:** F2TR.cs, Entry.Write and WriteExtraData (reservation names) **Problem:** "ExtraOffset2" + index equals "ExtraOffset" + "2...", so a version 4 file with 21 or more entries always throws 'Key already reserved' and cannot be saved. **Handled by:** Rust uses distinct names and can write them. The generator checks that C# still fails at 21; a Rust test round-trips 300 entries.
- **Where:** F2TR.cs, version 1 index count and the entry, group and point counts **Problem:** Counts are cut to a signed 16-bit value on writing. A version 1 mesh with more than 32767 vertices gives a file C# cannot read. **Handled by:** Rust returns an error on writing. The unreadable C# file is a fixture (1_too_many_indices).
- **Where:** GFX.Records.cs, Rect.Write and Matrix.Write **Problem:** A value that needs 32 bits (outside +/-2^30, e.g. a scale of 16384 or more) is written with a 5-bit width of 32, stored as 0. The tag is corrupt. **Handled by:** Rust returns an error on writing.
- **Where:** GFX.cs, ReadTags and DefineSprite **Problem:** Sprites nested in sprites are read recursively without a limit, so a damaged or crafted movie would overflow the stack. From reading the code, not run. **Handled by:** Rust keeps sprites nested more than 64 deep as raw tags. They write back unchanged.
- **Where:** GFX.cs, Read of compressed movies **Problem:** Bytes after the zlib data are dropped, and a stream that ends early is accepted, so a cut movie can open with tags missing and no error. **Handled by:** Same behaviour kept, with comments and fixtures.
- **Where:** GFX.cs, PaddingAlignment **Problem:** A PC movie whose length already is a multiple of 16 is read as having no padding, so after an edit that changes its size it is no longer padded. **Handled by:** Same behaviour kept, noted in the field's doc comment.
- **Where:** GFX.PlaceObject.Encode, Filters **Problem:** The filter count is cut to a byte, so more than 255 filters corrupt the tag. **Handled by:** Rust returns an error on writing.
- **Where:** FaceGenUtil.DetectBigEndian **Problem:** The byte order is guessed from one count. Big-endian files where it is 0 are read as little-endian: most then fail, and an empty EGM opens with a byte-swapped basis version. **Handled by:** Same behaviour kept, noted in a comment; fixtures for each format.
- **Where:** TRI.cs **Problem:** The UV count is lost when the UV flag is off. Labels lose bytes after a terminator, and non-ASCII characters become '?'. Per-face UVs with an empty UV list are written as a file that reads differently. **Handled by:** Same output kept. The first two have fixtures; the empty UV list has none.
- **Where:** EGM, EGT, CTL, TRI **Problem:** Bytes after the data are dropped on saving. **Handled by:** Same output kept, with a fixture for each format.

## Deliberate differences

- Writing fails where C# writes a corrupt file: 32-bit GFX bit fields, more than 255 filters, F2TR counts over 32767. The README says to keep C#'s output even when it is wrong; I chose an error here because the C# result is unreadable or damaged. Please confirm.
- Version 4 F2TR files with 21 or more entries can be written.
- GFX sprites nested more than 64 deep stay raw, with a note in typed_fallbacks.
- A failed Tag::set_bytes leaves the tag unchanged; C# leaves it half changed.
- 64-bit F2TR offsets and counts beyond 32 bits are errors; C# cuts them to the lower half and reads something. The damaged-file test allows only this difference.
- F2TR entries whose data overlaps to more than about 4 times the file's size are rejected, to limit memory.
- Counts whose product overflows 32 bits are errors; C# wraps them.
- GFX signatures that are not 3 characters cannot be written.
- In typed_fallbacks, reasons that were .NET's own exception texts are worded differently.

## Api

All files implement sb_io::SoulsFile (is, from_bytes, from_bytes_with(data, ignore_asserts), to_bytes) and serde. Fields are the C# names in snake_case.

// sb_gfx
Gfx { signature: String, version: u8, frame_size: Rect, frame_rate: u16, frame_count: u16, tags: Vec<Tag>,
      after_end: Vec<u8>, padding_alignment: u32, trailing: Vec<u8>, typed_fallbacks: Vec<String> }
  .frames_per_second() .is_compressed() .all_tags() -> iterator of &Tag (depth first)
  .characters() -> BTreeMap<i32, &Tag>
Tag { code: TagCode, long_header: bool, body: TagBody }
  Tag::new(code, body), .to_bytes() -> Result<Cow<[u8]>>, .set_bytes(&[u8]) (not for sprites; undo)
  .defined_character_id() -> Option<i32>, .first_fill() -> Option<ShapeFill>, Display
TagBody = Raw(Vec<u8>) | PlaceObject(Box) | RemoveObject2 | DefineSprite(Box) | DefineEditText(Box)
        | DefineShape(Box) | DefineExternalImage2(Box) | FrameLabel(Box)
TagCode(pub u16) with constants (TagCode::PLACE_OBJECT3, SHOW_FRAME, SYMBOL_CLASS, ...), .name(), Display
PlaceObject { move, has_image, reserved, depth, class_name, character_id, matrix, color_transform, ratio, name,
              clip_depth, filters, blend_mode, bitmap_cache, visible, background_color, clip_actions }  // Option = absent
DefineSprite { id, frame_count, tags }
DefineEditText { id, bounds, flags as bools, font_id, font_class, font_height, text_color, max_length,
                 layout: Option<EditTextLayout>, variable_name, initial_text }
DefineShape { id, bounds, edge_bounds: Option<Rect>, shape4_flags, records }  .first_fill(version)
DefineExternalImage2 { id: u32, bitmap_format, target_width, target_height, export_name, file_name, extra }
FrameLabel { name, extra }   RemoveObject2 { depth }   TextAlign(pub u8): LEFT RIGHT CENTER JUSTIFY
Rect { x_min, x_max, y_min, y_max, bits } .width() .height()   // twips in, pixels out; TWIPS_PER_PIXEL
Matrix { has_scale, scale_x, .. } .to_matrix3x2() -> [f32; 6] .set_matrix3x2([f32; 6]) .translate(dx, dy)
  // order M11 M12 M21 M22 M31 M32
ColorTransform, Filter { type: FilterType, data }, ShapeFill { kind: FillKind, type, color, bitmap_id, matrix } .repeats()

// sb_facegen
Egm { big_endian, vertex_count, basis_version, symmetric_modes, asymmetric_modes }
  .apply(&mut [Vector3], symmetric: &[f32], asymmetric: &[f32])   // pass &[] for C#'s null
  egm::Mode { scale, deltas: Vec<i16> } .delta(vertex) -> Option<Vector3>
Egt { big_endian, width, height, basis_version, symmetric_modes, asymmetric_modes }
  egt::Mode { scale, red, green, blue: Vec<i8> }
Ctl { big_endian, geometry_basis_version, texture_basis_version, {geometry,texture}_{symmetric,asymmetric}_modes: i32,
      {geometry,texture}_{symmetric,asymmetric}_controls: Vec<LinearControl>, races: Vec<Race> }
  .all_races() -> Option<&Race>   // the "All" race, not the list
  ctl::{RACE_NAMES, LinearControl { coefficients, label }, OffsetControl, RaceMorph, Race}
Tri { big_endian, vertices, stat_morph_vertex_count, triangles: Vec<[i32; 3]>, quads: Vec<[i32; 4]>, labelled_vertices,
      labelled_surface_points, extension_flags, uvs, uv_triangles: Option<..>, uv_quads: Option<..>,
      difference_morphs, stat_morphs }   .mesh_vertex_count() -> i64
  tri::{DifferenceMorph { label, scale, deltas } .delta(vertex), StatMorph { label, vertex_indices },
        LabelledVertex, LabelledSurfacePoint}
F2tr { big_endian, version: 1 | 4, entries: Vec<f2tr::Entry>, groups: Vec<f2tr::Group> }
  Entry { name, indices: Vec<i16>, extra_data: Option<Vec<i32>>, extra_data2: Option<Vec<i32>> }
  Group { name, id, points: Vec<Point { position, index }> }

## Changed existing

- tauri/README.md: two rows in the crate table, for sb-gfx and sb-facegen
- tauri/Cargo.lock: entries for the two new crates (written by cargo)

## New dependencies

- None new to the workspace. sb-gfx uses flate2 =1.1.8 (MIT OR Apache-2.0) with zlib-rs, the version sb-assets already pins

## Tests

Final run: cargo fmt --all --check clean; clippy -D warnings clean for both crates and all targets; cargo test all pass, 22 tests (sb-gfx 11, sb-facegen 11).

- Fixtures: values compared with C#'s JSON and written files compared byte for byte, including compressed movies and movies after the same edits in both languages. Files C# cannot read or write must fail in Rust too. sb-gfx has 0.69 MB, sb-facegen 0.67 MB.
- Damaged files against C#: 2640 changed movies all gave C#'s outcome. Of 3750 changed FaceGen/F2TR files, 38 differ, all F2TR files whose 64-bit offsets or counts exceed 32 bits; the test accepts those by their error text.
- Damaged files in Rust alone: 200 seeded changes for each fixture (20 for those over 10 KB) with no panic and with memory limits.
- "Ignore asserts" is tested directly on F2TR. GFX has no asserts, and neither format has nested readers.

## Unverified

- No real game files were available: every fixture is made with the C# library from random or hand-made values. Whether real .gfx, si.ctl, .egm, .egt, .tri and .flver2tri files round-trip is untested here.
- The claim that C# overflows its stack on deeply nested sprites comes from reading the code; 60 levels were run in C#, which works.
- Compressed output equals .NET's for the fixtures (up to about 9 KB uncompressed). Larger movies could compress differently, though they would decompress to the same data.
- Running all parity generators in one build was not tried, only each new one with -p:Only.
- Only tested on x64 Linux.
