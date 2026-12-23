# Port: script-misc

What the agent that wrote it reported.

## Crate

sb-scripts, sb-assets

## Ported

- sb-scripts::mqb (Formats/MQB): cutscenes, all five versions (DarkSouls2, DarkSouls2Scholar, Bloodborne, DarkSouls3, Nightreign) in both byte orders, read and write. Used by the Cutscene Editor, the MCP tools and CutsceneGameReader.
- sb-scripts::edd (EDD.cs): ESD descriptions, versions 1 and 2, 32-bit and 64-bit, read only because C# can't write them. Used by EsdBank.ReadEdd and ImportEdd.
- sb-scripts::bhv (BHV.cs, including the V12 offsets and the kind of file): versions 5, 6, 10 and 12, read and write. Used by the Behavior Editor and McpBhvTools.
- sb-assets::tpf ASTC decoder (AstcDecoder.cs): all 14 block sizes, linear and sRGB. Smithbox.Program uses TryGetBlockSize directly (Port/PortTexturesSwitch2.cs) and Decode only through the Switch 2 headerizer.
- sb-assets::tpf Switch 2 headerizer (Switch2Headerizer.cs). Used directly in Port/PortTexturesSwitch2.cs, and through Texture.Headerize in the texture viewer, model and FXR code.
- sb-assets::tpf Xbox 360 and PS5 headerizers (Headerizer.Read360Images and ReadPS5Images, and the DrSwizzler deswizzling they use). Used through Texture.Headerize and Headerizer.Headerize (TexturePool, TextureResource, TexUtils, PortTpf, MapObjExporter and others).

## Not ported

- **Item:** Formats/Morpheme (NMB, NSA, MorphemeBundle) **Reason:** Nothing in src/Smithbox.Program refers to it.
- **Item:** FormatReference.cs **Reason:** Nothing named HasFormatReference exists. The file only holds the attribute EldenRingAssetMask, set on one property (UnkModelMaskAndAnimID of MSBE's asset parts) and read by MapMsbPropertyView and MapEditorDecorations. It is used, but it belongs with the MSBE port, and there is no MSB crate here. Whoever ports MSBE must mark that field.
- **Item:** Making TPF textures for Xbox 360, Xbox One, PS5 and Switch 2, and headerizing Xbox One textures **Reason:** C# throws NotImplementedException for these too. Rust returns Unsupported.
- **Item:** Switch2Headerizer.GetBlockHeightLog2 and SecretHeaderizer.cs **Reason:** Nothing uses them.
- **Item:** Public TryGetFormatInfo, GetLayerCount, GetLayerLayout, GetLayerStride and Deswizzle of the Switch 2 headerizer **Reason:** Ported as private code: Smithbox.Program calls none of them directly.
- **Item:** Writing EDD, and recognising an EDD by its content **Reason:** C# has neither Write nor Is for it. Edd::to_bytes returns Unsupported.

## C# bugs

- **Where:** MQB header, value at 0x50 **Problem:** Read and dropped, then always written as 0, so a file with another value changes on saving. **Handled by:** Same output kept, covered by the fixture mqb/lossy.
- **Where:** MQB events **Problem:** An event's own timeline index and parent index are dropped and rewritten from the timelines, and events that no timeline refers to disappear on saving. Bytes after a text's terminator are lost too. **Handled by:** Same output kept, with a doc comment, covered by mqb/lossy.
- **Where:** MQB Parameter.Sequence, check for an unexpected value offset **Problem:** The condition joins two comparisons with && and can never be true, so a wrong offset is never reported. **Handled by:** Files that C# accepts are accepted here too.
- **Where:** MQB Parameter.Sequence with an unsupported value type and no points **Problem:** C# writes a malformed file without an error. **Handled by:** Rust returns an error when writing.
- **Where:** BHV writing **Problem:** Struct C count, string count and string offsets are cast to 16 bits without a check, so a large file is written broken. **Handled by:** Rust returns an error.
- **Where:** DrSwizzler PS5Deswizzle **Problem:** It stops 16 bytes before the end of the buffer, so when the buffer is exactly as long as the texture the last block (BC7, BC3) or two (BC1) stay blank. **Handled by:** Same output kept, with a comment.
- **Where:** DrSwizzler Xbox360Deswizzle **Problem:** Formats without a known alignment (BC4, BC5, BC7, B5G5R5A1, R16G16B16A16 and others) always fail, and so do odd data lengths, such as the 1x1 mipmap of an R8 texture. Small mipmaps, which share a tile on the console, come out wrong. **Handled by:** Same results kept: errors for the first two, the same bytes for the mipmaps.
- **Where:** Switch2Headerizer with a damaged header **Problem:** The block height isn't checked, sizes can overflow an int, and any size is allocated however little data there is. **Handled by:** Rust returns errors; see deliberateDifferences.

## Deliberate differences

- Switch 2: headerize fails if the block height (TexHeader::unk2) is outside 0..=21, if an image would start past 2 GB, or if the data is less than half of what the size needs. C# returns a mostly blank texture for the last. The test accepts that difference only for this error on Switch 2.
- Headerizing any platform: a texture in a format of unknown size fails if images x mipmaps exceed its length in bytes. C# returns a header with nothing behind it. This also applies to PC, PS3 and PS4.
- 64-bit offsets and counts that don't fit in 32 bits are errors, while C# cuts them to the lower half. The damaged-file tests allow an error here only if its message names such a number.
- EDD: a damaged file whose names overlap many times fails once the strings pass 8 times, or the copied names 64 times, the file's length.
- MQB: vectors and colors whose member count doesn't match, custom data not a multiple of 4 long, and points that don't match their sequence's type are errors when writing.
- The integer sizes are 64-bit, so textures whose size overflows an int in C# fail instead of being read with a wrong size.

## Api

// sb-scripts. All implement sb_io::SoulsFile (from_bytes, from_bytes_with(data, ignore_asserts), to_bytes, is) and serde.
pub use bhv::Bhv; pub use edd::Edd; pub use mqb::Mqb;

// mqb
Mqb { big_endian, version: MqbVersion, name, framerate: f32, resources: Vec<Resource>, cuts: Vec<Cut>, resource_directory, unused_timeline_slots: usize }
Mqb::new(version)
enum MqbVersion { DarkSouls2, DarkSouls2Scholar, Bloodborne, DarkSouls3, Nightreign }
Resource { name, parent_index: i32, r#type: i32, parameters: Vec<Parameter>, path: Option<String> }
Cut { name, unk44, duration, timelines: Vec<Timeline> }
Timeline { events: Vec<Event>, parameters, parent_index }
Event { id, resource_index, start_frame, duration, unk14, unk18, unk1c, unk20, parameters, transforms: Vec<Transform> }
Transform { frame: f32, translation, unk10, unk1c, rotation, unk34, unk40, scale, unk58, unk64 }  // Vector3
Parameter { name, member_count: i32, value: ParameterValue, sequences: Vec<Sequence> }
enum ParameterValue { Bool, SByte, Byte, Short, Int, UInt, Float, String, Custom(Vec<u8>), Color, IntColor, Vector2, Vector3, Vector4 }
ParameterValue::data_type() -> DataType   // member_count must match vectors (2-4), Color (3), IntColor (4)
Sequence { value_type: DataType, point_type: i32, value_index: i32, points: Vec<Point> }
Point { value: PointValue, unk08: i32, unk10: f32, unk14: f32 }
enum PointValue { Byte(u8), UInt(u32), Float(f32) }

// edd: read only, to_bytes and is don't work (use from_bytes)
Edd { long_format, version, function_specs, command_specs, machines, unk80, unk_b0: [i32; 4] }
FunctionSpec { id: i32, name, unk06: u8, unk07: u8 }   CommandSpec { id: i64, name, unk0e: i16 }
MachineDesc { id: i32, name, unk06: i16, param_names: [Option<String>; 8], states: Vec<StateDesc> }
StateDesc { id: i64, name, entry_commands, exit_commands, while_commands: Vec<CommandDesc>, pass_commands: Vec<PassCommandDesc>, condition_count: usize }
CommandDesc { name }   PassCommandDesc { pass_commands: Vec<CommandDesc> }

// bhv
Bhv { version: i16, unk02: i16, preamble: Vec<u8>, states: Vec<State>, animations: Vec<Vec<u8>>, struct_c_size: i16, struct_cs: Vec<Vec<u8>>, struct_ds: Vec<StructD>, strings: Option<Vec<String>> }
Bhv::default() (version 12), kind() -> BhvKind { Empty, Weapon, Base, Unknown }
state_size(), animation_size(), struct_da_size()  // records must have these lengths to be written
State { id: i16, kind: i16, body, data, transitions }   State::new(state_size)
Transition { target_state_index: i32, conditions: Vec<Condition>, params: Vec<u8> }
Condition { r#type, unk02, unk03, unk08, unk0b: u8, data: Vec<u8> }   StructD { unk10: i32, struct_das: Vec<Vec<u8>> }
bhv::v12::*  // offsets into bodies, animations, conditions and params of version 12

// sb-assets::tpf
Texture::headerize()  // and tpf::headerize(&Texture) -> Result<(Arc<[u8]>, HeaderizedType)>: now also Xbox360, Ps5 and NintendoSwitch2
AstcFormat::of(DxgiFormat) -> Option<AstcFormat { block_width, block_height, is_srgb }>  // = TryGetBlockSize
decode_astc(data: &[u8], width: usize, height: usize, AstcFormat) -> Result<Vec<u8>>  // R8G8B8A8; missing blocks stay 0
DxgiFormat::R8G8B8A8_UNORM_SRGB

// parity (C#): FormatFixtures<T>(fixtures, folder, values): Save, SaveEdited, SaveDamaged for any SoulsFile<T>

## Changed existing

- sb-scripts/src/lib.rs: the three modules and their re-exports, and the crate comment names them.
- sb-scripts/Cargo.toml: the description names the new formats.
- sb-assets/Cargo.toml and Cargo.lock: rayon, to decode large ASTC images on several threads as C# does.
- sb-assets/src/tpf/mod.rs: the modules astc and switch2, and the exports decode_astc and AstcFormat.
- sb-assets/src/tpf/dds.rs: the constant DxgiFormat::R8G8B8A8_UNORM_SRGB.
- sb-assets/src/tpf/headerizer.rs: Xbox 360, PS5 and Switch 2 instead of Unsupported; the padding closures became functions to share them; and a new limit for formats of unknown size, which let a small damaged texture take 560 times its size in memory. The limit applies to PC, PS3 and PS4 too.
- sb-assets/src/tpf/swizzle.rs: Xbox 360 and PS5 deswizzling, and extract_tile returns early for elements without bytes, which took seconds with damaged headers.
- sb-assets/tests/parity.rs: unsupported_platforms_fail now expects headerize to fail only for the Xbox One. Making textures must still fail for all four platforms.
- parity/Smithbox.Parity.csproj: one line that compiles the new FormatFixtures.cs, a helper shared by the MQB, EDD and BHV generators.

## New dependencies

- rayon 1.10 (locked at 1.12.0), MIT OR Apache-2.0: new for sb-assets, already in the lock file through sb-containers.

## Tests

Clean on the final code: cargo fmt --all --check, cargo clippy --all-targets -D warnings for both crates, and cargo test -p sb-assets (29 passed: 6 new in tests/console_textures.rs, 19 parity, 4 damaged).

sb-scripts: 39 passed (11 new in tests/mqb_edd_bhv.rs), but only when run from a scratch copy of tauri/ placed beside the full src/. In this worktree itself, cargo test -p sb-scripts FAILS in the existing tests/layouts.rs (2 of 3 tests), because the sparse checkout leaves out src/Smithbox.Data/Assets/EMEVD, which they read. It should pass in a full checkout.

What is compared with C#:
- 25 MQB, 9 EDD and 16 BHV files by value; MQB and BHV also byte for byte after writing, and after one edit each.
- 60 to 100 damaged variants of every such file, compared with C#'s result, plus 300 more per file for panics and memory (limit 1 MB + 64 x length).
- 1970 console textures by the hash of the whole DDS (538 Xbox 360, 538 PS5, 894 Switch 2; errors must match too).
- ASTC: every block mode with each partition count, and mostly well-formed blocks, for all 14 sizes in all three variants, and all 65536 HDR constants. A one-off run with 12 times as many blocks (about 6 million) also matched.
- 6000 console textures with random headers for panics and memory (limit 4 MB + 160 x length).

The four generators reproduce the same fixtures when run again, also when all generators are compiled together.

## Unverified

- No real game file was read: every fixture is synthetic. Whether the console textures look right is only as good as the C# code they match.
- The EDD fixtures are built by hand in the generator, since C# can't write the format. They follow the layout C# reads, not a file from a game.
- The sb-scripts fixtures now take 1.87 MB and the sb-assets ones 2.32 MB. The latter were already 2.22 MB, over the limit of about 2 MB; mine add 0.1 MB.
- Memory for damaged MQB and BHV files is bounded by tests, not by a limit in the code: a crafted file whose offsets all point at the same data could still multiply it, as in C#.
- Decoded ASTC can take over 100 times the data's length in memory, since one byte can become 36 and the result is copied once.
- Two loops have only been tried with small damaged textures, up to 32 KB: Xbox 360 textures with many tiny images can still take a noticeable part of a second in a debug build.
- README.md still lists the old formats for sb-scripts. I left it alone, as other agents may be editing the same table.
