# Port: nav

What the agent that wrote it reported.

## Crate

sb-nav (tauri/crates/sb-nav), generator parity/Generators/NavFixtures.cs

## Ported

- NVA with every version in the C# enum: AC6 nav volume (NVVA), old BB test map, DS3/BB, Sekiro, AC6, ER/NR, Duskbloods. Covers all sections including the empty section 12, NR's section 14 and the Duskbloods point lists, plus the private EmptyGateNodeIndex, which affects output and is a public field here
- NVC versions 1 to 3
- NVM in both byte orders, with the box tree, entities, trailing data and triangle flag constants
- MCP and MCG in both byte orders, with trailing data and the checks C# makes before writing
- NGP: Vanilla (32-bit) and Scholar (64-bit), both byte orders, with split trees and the Ids helpers as ngp::ids

## Not ported

- **Item:** NVM.fileName **Reason:** C# never reads or writes it; the caller has to keep the name
- **Item:** ToString overrides, the RotationRadians attribute **Reason:** Display metadata for the C# property editor. That the rotation is in radians is in the doc comment
- **Item:** PointListSection.Index **Reason:** Follows from the field (point_lists11/12/13), so it can't be set wrongly
- **Item:** Separate NVC.Connector class **Reason:** Same layout and fields as NVA.Connector, so nvc uses nva::Connector

## C# bugs

- **Where:** NGP.Read, detection of the byte order **Problem:** Only 0x100 counts as big-endian, so a big-endian Scholar (version 2) file that C# itself writes can't be read again **Handled by:** Read correctly here; the bytes written are the same. No known game has such files
- **Where:** NGP writing: Faces.Count, Edges.Count, FaceIndices.Count, node indexes, start of a node's faces **Problem:** Cast to short unchecked, so a mesh with more than 32,767 faces (or 65,535 node faces) is written as a file that can't be read **Handled by:** Writing fails with an error
- **Where:** NVA.Navmesh.GiveGateNodes and the gate node count **Problem:** Cast to short unchecked, so a file with more than 32,767 gate nodes can't be read again **Handled by:** Writing fails when a navmesh with gate nodes is affected. For navmeshes without any, the harmless wrapped index is kept as in C#
- **Where:** NVA.Read, connectors without section 5 or 6 **Problem:** The connection lists stay null, so the file opens but saving throws **Handled by:** Reading fails if a connector refers to missing connections; otherwise the lists are empty and the file can be saved
- **Where:** NVA.Write, gate nodes **Problem:** The version of section 8 is chosen from the file version. A DS3/ER file with version 2 gate nodes loses Unk14 (and can't be written with more than 16 costs); an old BB file with gate nodes loses them **Handled by:** Output kept as in C# (fixtures gate_nodes_1, gate_nodes_2, old_with_gate_nodes)
- **Where:** NVA.Write and NVC.Write **Problem:** Silently dropped on save: gate nodes and connections nothing refers to, sections 5/6 without section 4, data in section 12. Order of sections and the magic are normalised **Handled by:** Output kept as in C#, with fixtures
- **Where:** NVM.Triangle **Problem:** Flags are sign-extended, so DISABLE (0x8000) reads as -32768 and 'Flags == DISABLE' is false. An ObstacleCount above 0x3FFF spills into the flags on writing **Handled by:** Flags are a u16 here, which writes the same bytes. The spill is kept and documented
- **Where:** NVM.Box and NGP.SplitNode readers **Problem:** A tree that contains itself overflows the stack and ends the program; shared nodes can multiply without limit **Handled by:** At most 100 levels, and a limit on how much may be read in total; both give an error
- **Where:** NVA.Read and NVC.Read, section count **Problem:** A negative section count is taken for zero, so a damaged file opens empty and saving loses everything **Handled by:** Reading fails
- **Where:** NGP.Mesh.Write **Problem:** FaceFlags and Faces can have different lengths, which writes a wrong file **Handled by:** Kept as in C#; the field's doc comment says they must match

## Deliberate differences

- Everything under csharpBugs that is said to fail, or to be read, here
- NVA sections are Section { version, entries } rather than a List subclass; Nva::without_sections(version) is added
- trailing_data is an empty Vec where C# has null
- Lists may in total take 4 times the file's size plus 64 KiB, so a file that shares lists more than that can't be read (C# writes none)
- 64-bit offsets beyond 2 GiB fail; C# cuts them to 32 bits and reads from elsewhere
- Only with 'Ignore asserts': a navmesh section of version 19 in a DS3/ER/old BB file is read in the ER layout. In C# 19 happens to be its internal number for the Sekiro layout
- Trees deeper than 100 levels can't be read or written (the C# NGP rebuilder stops at depth 10 and the NVM box quadtree has depth 3)

## Api

// All implement sb_io::SoulsFile (from_bytes, from_bytes_with, to_bytes, is, validate), Clone, PartialEq, Serialize, Deserialize
// `is` is always false for Nvm, Mcp and Mcg: go by the extension.
pub use {Mcg, Mcp, Ngp, Nva, Nvc, Nvm}; pub mod mcg, mcp, ngp, nva, nvc, nvm;

struct Nva { version: NvaVersion, navmeshes: Option<Section<Navmesh>>, face_datas, node_banks, entries3, connectors,
  level_connectors, entries9, entries10, entries11, entries13, entries14, point_lists11/12/13: Option<Section<PointList>>,
  has_section12: bool, section12_version: i32 }        // default(): empty ER file
Nva::without_sections(version) -> Nva
enum nva::NvaVersion { ArmoredCore6NavVolume=1, OldBloodborne=3, DarkSouls3=4, Sekiro=5, ArmoredCore6=7, EldenRing=8, Duskbloods=19 }
struct nva::Section<T> { version: i32, entries: Vec<T> }  // new(version); default() is version 1. Navmeshes: 2 DS3, 3 BB/AC6, 4 others
struct nva::Navmesh { position: Vector3, position_w, rotation /*radians*/, rotation_w, scale, scale_w, name_id, model_id,
  face_data_index, unk3c, face_count, unk4c, unk44: f32, unk50, unk54, unk58, unk5c, connected_navmeshes: Vec<i32>,
  gate_nodes: Vec<GateNode>, empty_gate_node_index: Option<i16> }
struct nva::GateNode { position, connected_navmesh_index: i16, node_sub_id: i16, neighbour_gate_node_costs: Vec<i16>, unk14: i32, unk18: i64 }
struct nva::Connector { main_name_id, target_name_id, unk14, unk1c, nav_mesh_connections: Vec<NavMeshConnection>, graph_connections: Vec<GraphConnection> }
struct nva::NavMeshConnection { face_index, edge_index, opposite_face_index, opposite_edge_index }
struct nva::GraphConnection { node_index, opposite_node_index }
struct nva::NodeBank { bank_id, faces: Vec<NodeBankFace> /*max 64*/, entity_id, unk0c }
struct nva::NodeBankFace { face_index, collision_id }
struct nva::LevelConnector { position, position_w, navmesh_id, unk14, unk18, unk1c }
struct nva::PointList { header: Vec<i32>, points: Vec<Vector4> } // header length POINT_LIST_HEADER (5), section 13: POINT_LIST_HEADER_13 (9)
also nva::{FaceData, Entry3, Entry9, Entry10, Entry11, Entry13, Entry14}

struct Nvc { version: i32, map_uid: u32, opposite_map_uid: u32, connectors: Vec<nva::Connector> }

struct Nvm { big_endian, vertices: Vec<Vector3>, triangles: Vec<Triangle>, root_box: SearchBox, entities: Vec<Entity>, trailing_data: Vec<u8> }
struct nvm::Triangle { vertex_index1..3, edge_index1..3, obstacle_count: i32, flags: u16 }  // nvm::triangle_flags::{GATE, DISABLE, ...}
struct nvm::SearchBox { min_value_corner, max_value_corner, triangle_indices: Vec<i32>, child_box1..4: Option<Box<SearchBox>> }  // children()
struct nvm::Entity { entity_id: i32, triangle_indices: Vec<i32> }

struct Mcp { big_endian, unk04, rooms: Vec<Room>, trailing_data }
struct mcp::Room { map_id: u32, local_index, bounding_box_min, bounding_box_max, connected_room_indices: Vec<i32> }
struct Mcg { big_endian, unk04, nodes: Vec<Node>, edges: Vec<Edge>, unk18, unk1c, trailing_data }
struct mcg::Node { position, connected_node_indices, connected_edge_indices, unk18, unk1c }
struct mcg::Edge { node_index_a, unk_indices_a, node_index_b, unk_indices_b, mcp_room_index, map_id: u32, unk20: f32 }
// Mcp and Mcg fail to write if an index is out of range

struct Ngp { big_endian, version: NgpVersion {Vanilla=1, Scholar=2}, map_id: u32, gates: Vec<Gate>, gate_links: Vec<GateLink>,
  gate_edge_refs: Vec<u32>, mesh_gate_indices: Vec<i16>, meshes: Vec<Mesh> }   // map_index() -> u8
struct ngp::Gate { position, id, edge_count, side_a_edge_start, side_b_edge_start, mesh_a_id, mesh_b_id, link_count, link_start }
struct ngp::GateLink { edge_ref: u32, target_gate: i32, cost: f32 }
struct ngp::Mesh { id, runtime_slot, bounding_box_min/max, gate_count, gate_start, vertices, face_flags: Vec<u32>, faces: Vec<Face>, edges: Vec<Edge>, split_tree_root: SplitNode }
struct ngp::Face { v1..v3: i16, half_edge1..3: u16 }
struct ngp::Edge { vertex_a, vertex_b, face0_next, face0_prev, face1_next, face1_prev, face0, face1: i16 }
struct ngp::SplitNode { split: f32, left, right: Option<Box<SplitNode>>, face_indices: Option<Vec<i16>> }
mod ngp::ids { NONE; map, mesh, edge_ref, gate, map_of, mesh_of, index_of }

## Changed existing

- tauri/Cargo.lock: the entry for sb-nav, added by cargo. No existing crate, and no file under src/, was changed
- tauri/README.md was not changed: its table of crates still needs a row for sb-nav, left out because parallel worktrees would conflict there

## New dependencies

None.

## Tests

cargo test -p sb-nav: 17 passed, 0 failed (10 parity, 7 damaged). cargo clippy -p sb-nav --all-targets -- -D warnings and cargo fmt --all --check are clean. The generator writes 254 fixture files (850 KB); a second run into an empty folder gave identical files. Parity compares every value C# reads and every byte it writes for about 110 files. Files that C# reads but writes differently have a .written with C#'s output. damaged_files_match makes 40 changes to each file that C# can read and write (about 4,000 in total, about 800 with asserts ignored) and compares the outcome with C#'s: both fail, or the bytes written have the same hash. The exceptions it allows are 64-bit offsets beyond 2 GiB and negative counts; negative section counts were the only mismatches (4) before that second allowance was added. damaged_files_fail_cleanly makes 400 seeded changes per file with a memory limit of 1 MiB + 64 times the file. Separate tests cover trees that contain themselves, shared trees and lists, and sections that repeat.

## Unverified

- No real game file was tested: all fixtures are written by the C# library with random values, or patched from such files
- That the C# round-trips every game file is only a claim in its comments
- Every version of NVA and NVC is covered, but NVA versions are combined with navmesh section versions 2, 3 and 4 regardless of which a game has
- The total size limit on lists (4 times the file) and the depth limit of 100 are assumptions about real and modded files
- Only run on Linux x64. No float with a NaN was added on purpose; only the damaged files may contain some
- The allowance for negative counts in damaged_files_match covers any 'Negative count' error, so a later mismatch of that kind would not be reported
- In one check command I ran 'python -' by mistake, against the rule. It read no script, only waited for input, and I stopped it. One cargo run without CARGO_TARGET_DIR built into tauri/target; I moved that folder to tmp-nav/stray-target
