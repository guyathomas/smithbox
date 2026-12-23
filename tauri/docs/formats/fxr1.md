# Port: fxr1

What the agent that wrote it reported.

## Crate

sb-fx (module fxr1, folder tauri/crates/sb-fx/src/fxr1; lib.rs only declares the module and re-exports Fxr1)

## Ported

- FXR1 reading and writing: v1 narrow (DS1), v1 wide (DS1R), v2 (BB), each in the byte orders the C# reads; also v2 narrow, and v2 big-endian writing (C# writes it but can't read it)
- All 75 node types (74 ids up to 140, containers 141-148, ranged 149-152 as three variants that keep node_type), 16 field types, 19 action data types with the DS1R extra block, 8 modifiers, v2 records
- The full writer layout: sections, depth-first unit order, deferred transitions, evaluators, v2 packed tail / roots' 141 nodes / colour sections, learned field data orders, pointer and node tables, the v2 header's root list offset
- The garbage words (upper halves of 64-bit values), kept by offset and put back by offset
- NodeTypeId as Node::type_id()
- Generic access to the graph: Fxr1::links, map_links, walk (the basis for porting Fxr1Structure later)

## Not ported

- **Item:** XML form (XmlSerializer attributes, *Ref classes, XID, ToXIDs/FromXIDs, Flatten/Unflatten, ShouldSerialize*) **Reason:** Smithbox.Program doesn't use it. The XML entry points were already removed from the C#, and Flatten/Unflatten have no callers
- **Item:** All* lists as separate members, and AllFXNodePointers **Reason:** The arenas are those lists, in the same order. The pointer objects are only an artefact of reading, and nothing outside FXR1 uses any of them
- **Item:** ClusterAppearanceBillboardActionData71.Unk6 **Reason:** Never read or written by the C# (its own comment calls it a possible mistake)
- **Item:** IntTick.ReadListDirectly/WriteListDirectly and the DEBUG_ pointer tables **Reason:** Dead code; the pointer table is still read, for its garbage words and to fail on the same files
- **Item:** Fxr1Structure / Fxr1Model (editor side) **Reason:** Belongs to visual-fx-model, not to the format

## C# bugs

- **Where:** FxrEnvironment.WriteFXNodeTable / FXR1.Read **Problem:** The node table at the end of a file is never read, so non-zero garbage words in it are lost on save (0 is written) **Handled by:** Output kept the same; comment in read.rs; garbage fixtures have a .written file with what C# writes
- **Where:** FxrEnvironment.GetFXActionData **Problem:** Action data is registered only after its parent container has been read. If that parent hasn't been read yet and refers to the same data, the data is read twice, so sharing is lost and the saved file grows. It also happens to files the C# itself wrote when data is shared between containers **Handled by:** Reproduced exactly (comment on FrameObject::ActionData); fixtures ds1_twice and ds1r_twice
- **Where:** FXNodePointer / FXContainer.Read **Problem:** If two containers share a node list and one is reached from the other, the pointer that is still being read gives a null node, which the next save drops **Handled by:** Reproduced exactly; fixtures ds1_loop and ds1r_loop
- **Where:** FXR1.Write / Read, Version 2 with BigEndian **Problem:** Writes a big-endian 0x20000 that its own Read rejects **Handled by:** Same bytes written, same rejection when reading
- **Where:** FXR1.Read, wide detection **Problem:** A v2 (BB) file whose header word at 0xC is garbage other than 0 or 0xCDCDCDCD is taken for a narrow file, although other v2 garbage may have any value **Handled by:** Kept
- **Where:** FxrEnvironment, reading and writing **Problem:** Recursion per object: a long enough chain of states or nodes is a stack overflow, which kills the process and can't be caught **Handled by:** Rust uses its own stack; tested with 50,000 nested nodes and 50,000 chained states

## Deliberate differences

- The object graph is arenas with typed ids (Id<T>) instead of references. Objects nothing refers to aren't written, as in C#
- Field values are plain values: C# would write one FXField instance that is assigned to two slots only once. Reading never makes such instances
- A state, transition or action list at offset 0 is an error when reading; C# reads nulls and then fails to write
- Limits against overlapping data: reading may use 256 KiB plus 64 times the file's size, and writing stops when shared lists are repeated 64 times more often than there are items. C# would run out of memory or never end
- C# sets ActionData.ParentContainer while writing; here the parent is worked out without changing the effect

## Api

sb_fx::Fxr1 (also sb_fx::fxr1::Fxr1), implements sb_io::SoulsFile: is, from_bytes, from_bytes_with(data, ignore_asserts), to_bytes. serde on everything; Default is an empty v1 file.

pub struct Fxr1 {
  version: i32 /*1, or 2 for BB*/, big_endian: bool, wide: bool, unk1: i32, unk2: i32,
  root: Option<NodeId>,
  nodes: Arena<Node>, containers: Arena<Container>, states: Arena<State>, transitions: Arena<Transition>,
  actions: Arena<Action>, action_data: Arena<ActionData>, modifiers: Arena<Modifier>, records: Arena<Record>,
  garbage: BTreeMap<i64, u32>,
}
impl Fxr1 {
  fn links(&self, ObjectId) -> Vec<ObjectId>                    // what an object refers to, file order
  fn map_links(&mut self, ObjectId, impl FnMut(Option<ObjectId>) -> Option<ObjectId>)   // to clone or remap
  fn walk(&self, start: ObjectId) -> Vec<ObjectId>              // depth first, each once
}
enum ObjectId { Node(NodeId), Container(..), State(..), Transition(..), Action(..), ActionData(..), Modifier(..), Record(..) }

Id<T>: Copy + Eq + Hash; new(u32), index(). Aliases NodeId, ContainerId, StateId, TransitionId, ActionId, ActionDataId, ModifierId, RecordId
Arena<T>: push(T) -> Id<T>, get, get_mut, len, is_empty, iter() / iter_mut() -> (Id<T>, item), [id] (panics if missing). Nothing is removed; unreferenced objects just aren't written.

struct Container { unk_flag1..3: u8, nodes: Vec<Option<NodeId>>, action_data: Option<ActionDataId>, modifier: Option<ModifierId>,
  v2_count2 /*-1 = same as count*/, v2_unk10, v2_unk14: i32, record: Option<RecordId>, v2_packed_read: i32 /*-1 = decide by action type*/ }
struct State { transitions: Vec<TransitionId>, actions: Vec<ActionId> }
struct Transition { target_state: Option<StateId> /*None ends the effect; must be in a root*/, evaluator_node: Option<NodeId> }
struct Action { action_type: i32, container: ContainerId }
struct ActionData { parent_container: Option<ContainerId> /*made anew on save*/, resources: Vec<ResourceEntry{unk, data: Field}>, data: ActionParams }
struct Record { data: Vec<u8> }  fn kind()

enum Node { IntNode { value }, IntArrayNode { values }, IntSequenceNode3 { ticks }, ..., EffectCallNode { effect_id, container, unk },
  ActionCallNode { action_type, container, unk }, Node2Node120..127 { node1, node2 },
  EffectCreateNode133 { effect_id, v2_unk10, v2_unk18, v2_unk20, unk, container1, container2, states, v2_node },
  EffectCreateNode134 { effect_id, unk, nodes }, ContainerNode { node_type, unk, container },
  RangedFloat3SequenceNode { node_type, ticks: RangedFloat3Ticks }, RangedColor3SequenceNode { node_type, ticks: RangedColor3Ticks } }
enum Field { ConstFloatSequence { ticks }, FloatSequence { ticks }, RangedFloatSequence { ticks, min, max }, ..., ConstFloat { value }, FieldType25..27, Empty {} }
enum Modifier { FxModifier0TrimParamList { unk }, FxModifier1MoveEffect {..}, ..., FxModifier7 { unk } }
enum ActionParams { ClusterAppearancePointSpriteActionData27(Box<..>), ..., FxActionData117(Box<..>) }  // a struct per type, fields as in C#; ds1r_data: Option<Ds1rExtraNodes> must be Some when wide
Node, Field, Modifier and ActionParams: fn type_id(&self) -> i32
Ticks: FloatTick, IntTick, Float3Tick, ColorTick, Color3Tick

Record layouts are declared with macros in fxr1/wire.rs, private to fxr1.

## Changed existing

- tauri/Cargo.lock: the entry for sb-fx (the workspace picks up crates/* by itself). No existing crate was changed
- README.md's crate table was not touched, to avoid conflicts with the fxr3 and ffxdlse worktrees: it still needs a row for sb-fx
- New files outside the crate: parity/Generators/Fxr1Fixtures.cs

## New dependencies

- none new to the workspace (serde; serde_json for tests; both already used)

## Tests

cargo fmt --all --check, cargo clippy -p sb-fx --all-targets -- -D warnings and cargo test -p sb-fx are all clean: 10 tests pass (8 in tests/fxr1.rs, 2 in tests/fxr1_damaged.rs). Fixtures: 118 files, 876 KB; generating them a second time gave the same files (checked before the last change, which only shortened the big-endian JSON).
- 41 effects with JSON over ds1, ds1_be, ds1r, ds1r_be, bb, bb_narrow (empty, bare, small, every node type, every action data and modifier type, random graphs with sharing and loops, garbage words) plus 4 hand-patched files: values equal, bytes equal to what C# writes after reading. Big-endian files have the same values as their little-endian twin, which the generator checks.
- 7 changes to each effect before writing (byte order, width, version, packing, garbage, transitions, action types): same hash as C#.
- About 4,770 damaged files (byte changes, cuts, offsets swapped for others of the file, a fifth with asserts ignored): the same hash as C# wherever C# can read and write the file, and a failure wherever C# fails. Unreadable and unwritable are not told apart.
- 150 random damages per file with an allocation counter: no panic, at most 1 MiB + 256 times the file's size in use.
A one-time larger run (931 effects, about 37,400 damaged files) also had no difference; it isn't kept.

## Unverified

- No real game file was tried: none are available here. All fixtures are made up and written by the C# library, so whether games' files round-trip rests on the C# doing so
- That the read limits never reject a real effect is reasoned, not tested. The worst case found for a file without overlaps is about 35 times its size, against a limit of 64 times plus 256 KiB
- NaN values are not compared explicitly
- Files over 2 GB and speed on large files were not tested
- Tests were run on Linux only
