# Port: ffxdlse

What the agent that wrote it reported.

## Crate

sb-fx

## Ported

- FFXDLSE.cs -> ffxdlse::FfxDlse: both stream formats (DS2/DS2S "DLsE" 1.3 with object lengths, DES "DLSE" 2.1 without), class table, per-object class versions
- FXEffect.cs (DES v3/v4, v5, and DES wrapper effects with Variants), ParamList.cs, StateMap.cs, State.cs, Action.cs, Trigger.cs, ResourceSet.cs, Primitive.cs
- Param.cs and ParamDes.cs: all 38 param classes and the 30 DES type ids (DES_BODY_TYPES)
- Evaluatable.cs: all 18 opcodes, and ToString as Display
- FfxSchema.cs: FfxSchema::parse, layouts, per-count variants, game aliases, enums, node types. FfxActionView -> ActionView; GetValue/SetValue -> Param::constant / Param::set_constant
- ESDDLSE.cs -> esddlse::EsdDlse (DES ESD, stream 2.3, big-endian). It shares no base classes with FFXDLSE in the C#, only the idea of the serializer, so the module stands alone apart from two small count helpers
- parity/Generators/FfxDlseFixtures.cs (316 files, about 763 KB)

## Not ported

- **Item:** Clone.cs (FFXDLSE.Clone overloads) **Reason:** Every type derives Clone, which copies versions and file types as they are
- **Item:** Commented-out XML serialization **Reason:** Disabled in the C#
- **Item:** FfxSchema.Load(path) **Reason:** parse takes the text; reading the asset belongs to the caller
- **Item:** FfxActionView.SetValue by index or name **Reason:** The view borrows the list immutably: use index_of(name), then params[i].set_constant(value)
- **Item:** EsdDlseConvert (ESDDLSE to and from the ESD model, Problems, EstimateHeaderA) **Reason:** It is in Smithbox.Program/Editors/ESD Editor/Framework, outside this task, and needs sb-scripts' Esd. It is needed before DES ESDs can be edited
- **Item:** ESDDLSE stream versions 2.0 and 2.1 **Reason:** The C# doesn't support them either; reading gives Error::Unsupported

## C# bugs

- **Where:** FFXDLSE.Read **Problem:** Bytes after the effect are ignored without an error, so a save drops them **Handled by:** Kept, with a doc comment; ds2_trailing and des_trailing fixtures
- **Where:** FFXDLSE.Is **Problem:** Also true for a Demon's Souls ESD, which has the same "DLSE" magic **Handled by:** Kept, with a doc comment and a test
- **Where:** FFXDLSE.FXEffect.Serialize **Problem:** Variants are written in the DS2 format too, and that file can't be read back **Handled by:** Output kept. The generator asserts that C# can't read it; there is no Rust test for it
- **Where:** FFXDLSE Param.Read / Evaluatable.Read / FXEffect.Deserialize **Problem:** Recursion has no limit, so a damaged file with deep nesting should overflow the stack and end the program (from reading the code, not tried) **Handled by:** Nesting deeper than MAX_DEPTH (128) is an error, both reading and writing
- **Where:** FFXDLSE.FXSerializable.Write and Param.Serialize **Problem:** Writing a new object to DES sets its version and file type for good; switching the file or a clone to DS2 afterwards writes DES versions **Handled by:** Writing doesn't change the object
- **Where:** FFXDLSE.Param.Serialize **Problem:** 14 param types have no DES type id, which only shows as an exception when saving **Handled by:** Error::InvalidOperation; the generator checks that C# fails for each
- **Where:** ESDDLSE.AllEvents / Write **Problem:** Host events in a state reachable only as a target, not in the map's state list, aren't found, so the class isn't listed and writing throws. A file that can be read can't be saved **Handled by:** The class is listed whenever a host event is actually written. Same bytes wherever the C# succeeds
- **Where:** ESDDLSE.Read **Problem:** The target loop looks for the smallest remaining id with LINQ on every step, which is quadratic **Handled by:** Ordered map

## Deliberate differences

- class_version and file_type are Option: None is a new object that gets the format's version or type when written (the C# nullable backing fields). Param::file_type() gives the C# FileType getter's value
- Nesting is limited to 128 levels of params, conditions and wrapper effects
- A wrapper effect's unused members are default values instead of null
- The eight binary evaluators are one variant, Binary, with a BinaryOperator
- ESD objects are in lists on EsdDlse, referred to by StateId, TransitionId and EventId, so shared objects stay shared. Unreferenced ones aren't written
- ESD: null list items and maps that are null or used twice are refused when reading. The C# library reads them, but the editor's converter throws on them, so nothing editable is lost. None of the damaged-file comparisons hit this
- ESD: host events in unlisted states can be written, where C# throws
- ActionLayout::for_count returns a borrowed Slots view instead of a cached copy
- Schema game names must match exactly; Enum.TryParse would also take "0"

## Api

use sb_io::SoulsFile; // from_bytes, from_bytes_with(data, ignore_asserts), to_bytes, is
// sb_fx re-exports FfxDlse and EsdDlse. All file types derive Clone, PartialEq, Debug, Serialize, Deserialize.

mod ffxdlse {
  const MAX_DEPTH: usize = 128;  const DES_BODY_TYPES: [(i32 /*des*/, i32 /*ds2*/); 30];
  enum StreamFormat { DS2, DES }
  struct FfxDlse { format, effect: FxEffect }
  struct FxEffect { class_version: Option<i32>, id, param_list1, param_list2: ParamList, state_map: StateMap,
                    resource_set: ResourceSet, variants: Option<Vec<Variant>> }   // variants: DES wrapper, rest unused
  struct Variant { unk00: i16, hash: u32, effect: FxEffect }
  struct ParamList { class_version, unk04, params: Vec<Param> }      // ParamList::new(params)
  struct StateMap { class_version, states: Vec<State> }
  struct State { class_version, actions: Vec<Action>, triggers: Vec<Trigger> }
  struct Action { class_version, id, param_list }                     // Action::new(id, params)
  struct Trigger { class_version, state_index, evaluator: Evaluatable } // Trigger::new(index, body)
  struct ResourceSet { class_version, vector1..vector5: Vec<i32> }
  struct Param { class_version, file_type: Option<i32>, body: ParamBody } // From<ParamBody>
    fn file_type(&self) -> i32;  fn constant(&self) -> Option<ConstantValue>;
    fn set_constant(&mut self, ConstantValue) -> bool;
  enum ParamBody { Param1 { int }, Param5 { tick_ints }, Param37 { effect_id, param_list },
                   Param38 { action_id, param_list }, .. Param87 }    // C# class and field names; type_id()
  enum ConstantValue { Int(i32), Float(f32), Color(Vector4), Ints([i32; 2]), Floats(Vector2) }
  struct PrimitiveColor { class_version, r, g, b, a }                 // ::new(r, g, b, a)
  struct TickInt, TickFloat, TickFloat3, TickColor, TickColor3
  struct Evaluatable { class_version, body: EvaluatableBody }         // From<EvaluatableBody>, Display
  enum EvaluatableBody { Constant { value }, Evaluatable2 { unk00, arg_index }, Evaluatable3 { .. }, CurrentTick,
    TotalTick, Binary { operator, left, right }, Not { operand }, ChildExists, ParentExists, DistanceFromCamera,
    EmittersStopped }                                                 // ::binary(op, l, r), ::not(e), opcode()
  enum BinaryOperator { And, Or, GE, GT, LE, LT, EQ, NE }

  enum FfxGame { DES, DS2, DS2S, DS1, DS1R, BB }                      // from_name(&str), of(&FfxDlse)
  struct FfxSchema { value_types, des_value_types, evaluators, actions, enums, effect_params, node_types } // IndexMaps
    fn parse(&str) -> Result<Self>;  fn scheme_type(file_type, game) -> i32;  fn value_type(file_type, game);
    fn layout(action_id, game) -> Option<&ActionLayout>;  fn node_layout(effect_id, game)
  ActionLayout { param_counts, params, variants }.for_count(n) -> Slots { len, get, iter }
  struct ActionView<'a> { schema, game, def, slots, list }
    ::new(&schema, game, action_id, &param_list)   ::for_effect(&schema, game, &effect, second: bool)
    fits() misfit() param_def(i) name_of(i) index_of(name) get(name) type_of(i) value(name)
}

mod esddlse {
  const MAX_EVENT_ARGS: usize = 6;
  struct EsdDlse { header_a: u32, tail_value: [u8; 8], maps: Vec<Map>,
                   states: Vec<MapState>, transitions: Vec<Transition>, events: Vec<Event> }
  struct StateId(usize), TransitionId(usize), EventId(usize)          // places in those lists
  struct Map { id, initial: Option<StateId>, states: Vec<StateId>, transitions: Vec<TransitionId> }
  struct MapState { id, transitions, entry_events: Vec<EventId>, exit_events }
  struct Transition { evaluator: Vec<u8>, pass_events: Vec<EventId>, target: Option<Target> }
  enum Target { State(StateId), Transition(TransitionId) }
  enum Event { External(ExternalEvent { command_id, args }), Host(HostEvent { target }) }
}

## Changed existing

- Cargo.lock: the sb-fx entry, added by cargo
- No existing crate, workspace file or parity file was changed. README.md's crate table has no sb-fx row yet; left out because three worktrees add to this crate
- crates/sb-fx/Cargo.toml and src/lib.rs are new here, and the fxr1 and fxr3 worktrees will have their own versions to merge

## New dependencies

- indexmap 2 (Apache-2.0 OR MIT), for sb-fx; already used by sb-scripts, so nothing new in the workspace
- serde, serde_json and sb-io from the workspace

## Tests

cargo fmt --all --check: clean. cargo clippy -p sb-fx --all-targets -- -D warnings: clean. cargo test -p sb-fx: 17 passed, 0 failed (14 in tests/ffxdlse.rs, 3 in tests/ffxdlse_damaged.rs).

Fixtures compared by value and by bytes after writing: 122 effects (every param type in both formats, empty sequences, DES effect versions 3, 4 and 5 with ParamList and Param versions 1 and 2, wrappers including empty and nested, reordered, unknown and missing class names, trailing data), 8 effects read with asserts ignored, 18 ESDs. Files built from new objects and an edited file also match C#'s bytes.

3,360 files with one byte changed or cut short give the same result as in C# (unreadable, or the same hash of what is written), about 1,550 of them readable, partly with asserts ignored. A further 200 seeded changes per fixture check for panics and for memory (at most 64 KB plus 32 times the file size). Artificial nesting 50,000 or more levels deep fails with an error.

The schema test uses a trimmed copy of ffx_schema.json with odd cases added. Rerunning the generator gave identical fixtures.

## Unverified

- No real game files were available: every fixture is synthetic, written by the C# library, except the odd-ID ESD and the files with altered class tables, which the generator puts together itself
- Whether any original effect nests deeper than 128 levels. It seems very unlikely, but such a file would be refused
- The whole ffx_schema.json was only checked once by hand to parse without an error; only the trimmed copy is compared with C# value by value
- Stack use at 128 levels: about 200 KB in a release build, but between 800 and 1000 KB in a debug build. A debug build reading such a file on a 1 MB main thread (Windows) is close to the limit. The tests run on 2 MB threads
- Only run on Linux x64
- The README's request for both byte orders doesn't apply: effects are always little-endian and DES ESDs always big-endian in the C#
