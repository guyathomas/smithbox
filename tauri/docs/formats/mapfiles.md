# Port: mapfiles

What the agent that wrote it reported.

## Crate

sb-mapfiles (tauri/crates/sb-mapfiles)

## Ported

- BTPB: DS2 little-endian, DS2 big-endian, BB, DS3
- FVB: versions 1 and 2, all property types
- IVINFO (used by IrradianceVolumeBank)
- GRASS
- ACB: both byte orders, all six asset types, model members absent, empty and filled
- AIP
- MPW
- MSLD, with ExpandBoundsToEdges
- MFR, with ComputeCell, UpdateCells and Transform
- WALL: with and without the triangle list, nested cells
- NOJUMPWALL
- EDGE
- AITH, with the Selector accessors and MapName
- BREAKOBJ: the DeS, DS1/DS3 and BB layouts
- BREAKOBJ2
- BREAKGEOM, with SetMapID
- BreakPieces
- CLM2
- HKXPWV: DS1, BB and DS3 in both byte orders, and DES
- Generator: tauri/parity/Generators/MapFilesFixtures.cs (201 fixture files, about 400 KB, the same on a second run)

## Not ported

- **Item:** CCM **Reason:** No use in src/Smithbox.Program or Andre.Formats
- **Item:** FMB **Reason:** No use in src/Smithbox.Program or Andre.Formats
- **Item:** NVVE **Reason:** The class is unused. NavmeshGameReader in Andre.Formats only has the name as a file extension string and parses the bytes itself
- **Item:** ONAV **Reason:** Only named in two comments
- **Item:** PMDCL **Reason:** No use in src/Smithbox.Program or Andre.Formats
- **Item:** PRIB **Reason:** No use in src/Smithbox.Program or Andre.Formats
- **Item:** RMB **Reason:** No use in src/Smithbox.Program or Andre.Formats
- **Item:** ACB.Asset.GITexture.Unk14 **Reason:** C# neither reads nor writes it, so it never holds file data
- **Item:** BREAKOBJ's third layout (BB chalice map m29_00_00_00) **Reason:** C# refuses it with NotSupportedException; so does the port

## C# bugs

- **Where:** HKXPWV.Read / Write, big-endian DS1, BB and DS3 files (PS3 DS1) **Problem:** Version is read little-endian (0x1000000) and written back big-endian, so the first four bytes change from 00 00 00 01 to 01 00 00 00. The saved file looks little-endian and can't be read again. Confirmed by running the C#: 'Invalid struct sizes found in HKXPWV file.' **Handled by:** Output kept and covered by .written fixtures. The doc of Hkxpwv::version says to set it to 1 before writing to get a readable file
- **Where:** WALL.Cell.ReadCell **Problem:** Cells that contain themselves recurse until the stack overflows, which ends the whole program and can't be caught. Confirmed by running the C#. Cells that share children can also grow exponentially **Handled by:** Rust fails with an error past 100 levels, or when the file refers to the same data too many times
- **Where:** ACB.Read, byte order detection **Problem:** A big-endian file whose offset index is at a multiple of 0x10000 is taken for a little-endian one and can't be read. Confirmed with a file C# wrote itself **Handled by:** Kept, with a comment in acb.rs. Reading fails, so nothing is corrupted
- **Where:** ACB constructor **Problem:** new ACB() leaves Assets null, so a new file can't be written **Handled by:** The Rust default is an empty list
- **Where:** ACB.Model.MemberList.Write **Problem:** The member count is cast to short, so more than 32767 members make a broken file **Handled by:** Rust returns an error
- **Where:** HKXPWV.Write **Problem:** List counts are cast to ushort, so more than 65535 entries make a broken file. A new HKXPWV has version 0 rather than 1 **Handled by:** Both kept
- **Where:** HKXPWV.Read **Problem:** The game is guessed from the file size. A DS3 file without bone map entries has the size of a BB one and reads as BB, with some values under other field names. Empty files read as BB **Handled by:** Kept, with fixtures. The bytes survive a save
- **Where:** AITH.Read **Problem:** Bytes after the last whole 16-byte entry are dropped silently, so a save loses them **Handled by:** Kept, with a comment and fixtures
- **Where:** BTPB.Group / FVB.Volume writing **Problem:** Values the version or flags have no room for are dropped silently: a BTPB name when bit 0 of Flags08 is unset, and ColorMapName and TextureName3 in FVB version 1 **Handled by:** Kept, stated in the field docs
- **Where:** BinaryReaderEx, used by BTPB, WALL, NOJUMPWALL and BREAKGEOM **Problem:** 64-bit offsets and counts are cut to 32 bits, so damaged files that point far outside the data still read, sometimes as empty **Handled by:** Rust fails with an out-of-bounds error

## Deliberate differences

- ACB: Asset is a struct with a `kind` enum instead of a class hierarchy
- FVB: Property is {id, value: Int|Enum|Float|Bool} instead of a type with three value fields; `guid` is the 16 raw bytes
- MFR: the entry type is a newtype over u8 with constants, because C# keeps unknown values
- WALL: Triangle holds its cell in `cell`, which is flattened when serialized
- EDGE and the entries of AITH, MFR and others are named by module (edge::EdgeEntry, aith::Entry); the file types are also exported from the crate root
- Data reached by offset is limited to 16 times the file's size plus 64 KB in total (ACB, BREAKGEOM, BTPB, CLM2, FVB, WALL). C# has no limit. Files this crate writes stay far below it; a real file whose entries share one long block many times over would be refused
- BREAKOBJ refuses more than 1,048,576 objects, because objects without data take one bit in the file but 32 bytes in memory
- WALL refuses cells nested more than 100 deep
- BREAKGEOM set_map_id doesn't accept spaces or signs around the numbers, which byte.Parse does
- expand_bounds_to_edges takes the tolerance explicitly; C# defaults to 0.01

## Api

// All implement sb_io::SoulsFile: T::is(&[u8]), T::from_bytes(&[u8]), T::from_bytes_with(&[u8], ignore_asserts), file.to_bytes()
// All are Debug + Clone + PartialEq + Serialize + Deserialize. Defaults match C#'s constructors.
// is() is always false for Btpb, Edge and Hkxpwv: they can only be told by extension.
use sb_mapfiles::{Acb, Aip, Aith, BreakGeom, BreakObj, BreakObj2, BreakPieces, Btpb, Clm2, Edge, Fvb, Grass, Hkxpwv,
                  IvInfo, Mfr, Mpw, Msld, NoJumpWall, Wall};

Btpb { version: btpb::BtpbVersion, unk1c, unk28, groups: Vec<btpb::Group> }   // Group { name: Option<String>, flags08, .., probes: Vec<Probe> }
Fvb { version, volumes: Vec<fvb::Volume> }    // Volume { guid: [u8; 16], name, unk1c, fog_id, height_map_name: Option<String>, color_map_name, texture_name3, position, rotation, scale, properties }
fvb::Property { id, value: fvb::PropertyValue }   // Int(i32) | Enum(i32) | Float(f32) | Bool(u8)
IvInfo { version, sh_luminance: Vector4, unk18 }
Grass { bounding_volume_hierarchy: Vec<grass::Volume>, vertices: Vec<grass::Vertex>, faces: Vec<grass::Face> }
Acb { big_endian, assets: Vec<acb::Asset> }   // Asset { absolute_path, relative_path, kind: acb::AssetKind }
acb::AssetKind // Pwv | General | Model(Box<Model>) | Texture | GiTexture { unk10 } | Motion
acb::Model { members: Option<MemberList { unk00, items: Vec<Member { text, unk04 }> }>, draw_distance, .. }
Aip { version, block_id: aip::BlockId { index, region, block, area }, points: Vec<aip::AutoInvadePoint { position, rotation_y }> }
Mpw { version, panels: Vec<mpw::Panel { position, rotation }> }   // only rotation.y is saved; Panel::WIDTH, Panel::HEIGHT
Msld { version, hash, areas: Vec<msld::Area> }   // Area { entity_id, collision_number, unk0c, bounds_min, bounds_max, collision_position, edges: Vec<msld::Edge> }
msld::Area::expand_bounds_to_edges(&mut self, tolerance: f32)   // the Map Editor uses 0.01
Mfr { grid_depth, grid_size, origin, unk24, unk28, unk2c, entries: Vec<mfr::Entry> }
Mfr::update_cells(&mut self)   // call before writing after moving boxes
Mfr::compute_cell(&self, &mfr::Entry) -> u32
mfr::Entry::transform(&self) -> [[f32; 4]; 4];  set_transform(&mut self, [[f32; 4]; 4])
mfr::EntryType(pub u8)   // SAVE_LIMIT, MULTIPLAY_LIMIT
Wall { id: i64, points: Vec<Vector2>, triangles: Vec<wall::Triangle { cell: wall::Cell, shape_key: u32 }>, has_tree }
wall::Cell { index1, index2, index3, r#type: wall::CellType, collision_id, children: Vec<Cell> }   // None | Wall | Split
NoJumpWall { shape_keys: Vec<u32> }
Edge { id, edges: Vec<edge::EdgeEntry> }   // EdgeEntry { v1, v2, v3, unk2c, unk30, r#type: edge::EdgeType, variation_id, unk36 }
Aith { entries: Vec<aith::Entry> }   // selector, map_aa..map_dd, slot5, slot6, slot12, unk0b..unk0f
aith::Entry: index(), set_index(u32), block_index(), set_block_index(u8), r#type(), set_type(u8), map_name() -> String
BreakPieces { r#type: u8, pieces: Vec<u64> }   // BreakPieces::MAX_PIECES
BreakObj { big_endian, big_endian_header, version, objects: Vec<Option<BreakPieces>> }   // VERSION_DES, VERSION_BB
BreakObj2 { entries: Vec<breakobj2::Entry { object_instance_id, unk04, unk08, pieces: Vec<u64> }> }
BreakGeom { version, map_id: [u8; 4], entries: Vec<breakgeom::Entry { instance_id, unk00, model_id, pieces: BreakPieces }> }
BreakGeom::set_map_id(&mut self, "m60_45_36_10") -> sb_io::Result<()>;  BreakGeom::ASSET_MODEL_ID_BASE
Clm2 { meshes: Vec<clm2::Mesh { entries: Vec<clm2::Entry { unk00, unk02 }> }> }
Hkxpwv { version, game: hkxpwv::GameType, big_endian, des_unk0a, des_group_counts: [u16; 6], unk_c,
         bone_map_entries, anim_bone_entries, ragdoll_bone_entries }   // GameType: Ds1 | Bb | Ds3 | Des, serialized in upper case

## Changed existing

- tauri/Cargo.lock: the entry of the new crate, added by cargo. No existing crate, the README or its table of crates was changed; the README needs a row for sb-mapfiles

## New dependencies

None.

## Tests

cargo fmt --all --check: clean. cargo clippy -p sb-mapfiles --all-targets -- -D warnings: clean. cargo test -p sb-mapfiles: 26 passed, 0 failed (21 in parity.rs, 5 in damaged.rs).

parity.rs reads all 94 fixture files, compares every value with C#'s JSON and the written bytes with C#'s. It also compares the constructor defaults, MFR cells and transforms, MSLD bounds and AITH accessors with C#'s results, and checks values that don't fit.

damaged.rs makes 3,760 seeded changes to the fixtures and compares the outcome with C#'s (a hash of the rewritten file, or that it fails, part of them with asserts ignored). All match, except where C# cuts a 64-bit offset or count to 32 bits (10 cases when last listed), which the test accepts. It also makes 400 seeded changes or cuts per non-empty file, limited to 1 MB plus 64 times the file's size of memory, and tests files built to share data, nest endlessly or claim many objects. Nothing panicked or hung.

## Unverified

- No real game files were available: every fixture has made-up values written by the C# library. Whether vanilla files survive a save byte for byte is as unknown as it is for C#
- Whether any real file reaches the shared-data limit or the BREAKOBJ object limit; both are far above what is plausible, but were chosen, not measured
- Whether DS2's GITexture assets have 4 more bytes (Unk14) that both versions would lose on a save
- NaN floats aren't in the value comparison, since the JSON has no form for them; they are only moved as bytes
- The comparison of damaged WALL files counts files with endless cells as unreadable without running C# on them, because it would crash
- Tested on Linux only
