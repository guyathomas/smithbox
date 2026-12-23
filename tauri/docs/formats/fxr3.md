# Port: fxr3

What the agent that wrote it reported.

## Crate

sb-fx (module fxr3)

## Ported

- FXR.cs: the whole model (states, conditions, operands, nodes, configs, actions, properties, modifiers, section 10 lists, empty-offset flags, version 5 header lists)
- FXR.Read.cs: version 4 and 5, memory-based offsets, detection of empty-list style and ComponentHermite bounds, shared field blocks, unused words, left-over modifier offsets, shared modifier records
- FXR.Write.cs: two-pass layout and output
- FXR.Helpers.cs: Create (Fxr::new), DefaultEmptyOffsets, ComputeReferences, RebuildReferences, Walk, AllActions, FxrResources.Collect (Fxr::resources)
- FxrCurve.cs and FxrCurve.Evaluate.cs: decode, encode, bounds, scaling, same_shape, evaluation of every function
- FxrSchema.cs: parsing, layouts, slots, defaults, plain_links
- FxrActionView.cs: names, fields, properties, curves, section 10 lists, values as shown
- FxrConversions.cs: the whole table
- FxClone (Smithbox.Program) as as_new() on states, operands, nodes, configs, actions, properties and modifiers

## Not ported

- **Item:** FxrSchema.Load(path) **Reason:** Reading the file is left to the caller: FxrSchema::parse(&str). A byte order mark has to be stripped by the caller.
- **Item:** FxrActionView.Clone(FxrCurve) **Reason:** FxrCurve derives Clone.
- **Item:** Reader.UnresolvedShares **Reason:** A counter that nothing reads.
- **Item:** Modifiers on the properties of modifiers when writing **Reason:** The format can't store them and the reader never makes them. C# reserves field words for them that no record uses; Rust leaves them out.

## C# bugs

- **Where:** FXR.Write.cs, Alloc and the emit of sharedCopies **Problem:** If the fields of a shared block get shorter but still match the owner, the whole old copy is written into the smaller place and overwrites the start of the next block with other values. **Handled by:** Only as many words of the copy as the block now has are written. Where C# did no harm the bytes are the same; 2 edits in edits.txt are marked damaged and tested by value.
- **Where:** FXR.Write.cs, modifiers shared by properties in different orders or combinations **Problem:** A modifier that has to be stored a second time gets a second record, but no second place for its fields, and its first properties stay empty. FXR.Read expects a place for each record, so its cursor runs ahead: later blocks are taken for shared, or the file can't be read by Smithbox at all. **Handled by:** The second record is a full copy with its own properties and fields. Tested by reading back what is written. C#'s bytes aren't kept, as it can't always read them.
- **Where:** FXR.Read.cs, ReadNode **Problem:** A damaged file with a node that contains itself overflows the stack and ends the program. **Handled by:** Error for nodes more than 512 deep, and a limit on how much overlapping data is read.
- **Where:** FXR.Read.cs, Words and Ints **Problem:** Room is made for a damaged count before it is checked, up to several GB. **Handled by:** Counts are checked against the file's size first. The generator sets a heap limit so that C# fails quickly.
- **Where:** FXR.Read.cs, despite its 'lossless' comment **Problem:** Silently drops the unused bits of a property's type (2, 3, 8-11, 13-15), all but 4 bits of a condition's flags, and the constant or padding values of records and header (such as 0x08, 0x14, 0x68, 0x6C, 0x88). **Handled by:** Kept as in C#: the output is the same. Worth a check against real files.
- **Where:** FxrCurve.EncodeInto **Problem:** Clears the property's fields before it fails on an incomplete curve. **Handled by:** Checked first; the property stays as it was.

## Deliberate differences

- The two writer bugs above are corrected instead of keeping C#'s bytes, against the README's rule, because C# damages values or can't read its own file. Please confirm.
- Nodes more than 512 deep are an error, both when reading and writing.
- Reading fails when records overlap so much that more than 8 times the file's size plus 64 KB would be read. A file C# wrote doesn't reach this in the fixtures; it is a guard for damaged files.
- Shared modifiers are Arc<FxrModifier>. In C# an edit changes every property that shares the object; in Rust, Arc::make_mut ends the sharing and Fxr::replace_modifier changes it everywhere, with the same bytes as C#.
- How a file stored its fields is kept in Fxr::source and found by the SourceId of records, instead of references between objects. It isn't in JSON and doesn't count for ==. A record replaced by a new one, for example from JSON, is written with its own fields: right values, other bytes than an edit in place.
- Shared section 10 lists are known by action and index rather than by object, so after inserting, removing or replacing a list, the sharing may differ from C# (values stay right).
- A property function above 7 is FxrPropertyFunction::Unknown(n).
- Missing values of incomplete curves count as 0 in evaluate, where C# throws.

## Api

use sb_fx::Fxr; use sb_fx::fxr3::*;
impl SoulsFile for Fxr (is, from_bytes, from_bytes_with, to_bytes). DCX is up to sb-containers.

struct Fxr { minor: i16, version: FxrVersion, id: i32, states: Vec<FxrState>, root: FxrNode, sfx_references, external_values1, external_values2: Vec<i32>, zero_empty_offsets: FxrEmptyOffsets, component_bounds_from_last: bool, source: FxrSource }
  Fxr::new(FxrGame, id); all_actions(); replace_modifier(&old, &new); compute_references() -> FxrReferences { sfx, external_values1, external_values2 }; rebuild_references(); resources(&schema, game) -> Result<Vec<FxrResource { kind, id, action, name, texture_type }>>
FxrState { conditions }; FxrStateCondition { operator, unk1, target_state, left, right }
FxrOperand { type, has_value, raw_value, source }: float_value, set_float_value, int_value, set_int_value
FxrNode { type, configs, actions, children }: walk(), walk_mut(&mut f), all_actions()
FxrConfig { type, actions }
FxrAction { type, unk02, unk03, unk04, fields1, fields2: Vec<u32>, properties1, properties2: Vec<FxrProperty>, section10s: Vec<Vec<i32>>, source }: properties()
FxrProperty { value_type, function, loop, type_enum_b, fields, modifiers: Vec<Arc<FxrModifier>>, source }: type_enum_a(), pack_type_enum_b(), FxrProperty::constant(&words, game)
FxrModifier { type_enum_a, type_enum_b, fields, properties, source }: modifier_type(), value_type()
All but Fxr: as_new() = copy to add beside the original (C# FxClone). clone() = copy that replaces it (undo). `source` is SourceId::default() for new records; use ..Default::default().

FxrCurve { function, value_type, loop, constant: Option<Vec<f32>>, keyframes: Vec<FxrKeyframe>, component_keyframes: Option<Vec<Vec<FxrKeyframe>>>, duration, min, max, component_bounds_from_last }
FxrKeyframe { position, value: Vec<f32>, in, out: Option<Vec<f32>> }   // r#in, r#loop, r#type in Rust
  FxrCurve::decode(&property)?; encode_into(&mut self, &mut property, recompute_bounds)?; compute_bounds(); scale_component(i, factor); same_shape(&other); components(); sequence_duration(); evaluate(position) -> Vec<f32>

FxrGame { Ds3, Sdt, Er, Ac6, Nr }: ALL, name(); JSON names "DS3" etc.
FxrSchema::parse(json: &str)?  // fxr_schema.json; Serialize for the frontend
  source, actions: Vec<FxrActionDef>, enums, config_slots, slots; action(type), layout(type, game) -> Option<(&FxrActionDef, &FxrActionLayout)>, slot_of(config_type, action_type) -> Option<usize>, default_word(prop, field_type, component)
FxrActionDef::prop(name); FxrPropDef::is_unknown(); FxrActionLayout: words1(), words2(), fields2_skip(&action), fits(&action)

FxrActionView::new(&schema, &action, game)      // reads
FxrActionView::new(&schema, &mut action, game)  // reads and writes; set component_bounds_from_last from the file
  is_typed, layout, definition, names, describe, kind_of, is_stored, find_field
  get_words, get_int, get_float, get_bool, get_vector, get_value (as shown), conversions_of
  get_property -> Result<Option<&FxrProperty>>, default_property, get_curve (as shown), get_section10
  set_words, set_int, set_float, set_bool, set_vector, set_value (as shown), set_property, property_mut, set_curve(name, &curve, recompute: Option<bool>), set_section10
CONVERSIONS, FxrConversion::of(action, name, game), to_display, from_display, curve_factor, plain_links

## Changed existing

- tauri/Cargo.lock: the sb-fx package, as the crate is new. No existing crate, the parity project file or README was changed.
- For the merge: README's crate table has no row for sb-fx yet. Cargo.toml and lib.rs of sb-fx will conflict with those of the ffxdlse and fxr1 agents. This module needs regex, serde with the rc feature, and serde_json as normal dependencies.

## New dependencies

- None new in the workspace. sb-fx uses regex 1 (MIT OR Apache-2.0), serde 1 with its rc feature (MIT OR Apache-2.0) and serde_json 1 (MIT OR Apache-2.0), which were all in Cargo.lock

## Tests

cargo fmt --all --check, clippy -p sb-fx --all-targets -D warnings, and cargo test -p sb-fx are clean: 20 tests, all pass (17 in fxr3.rs, 3 in fxr3_damaged.rs). 67 effects by the C# library compared by value and byte for byte. 975 edits repeated on both sides: 965 have the same bytes, 10 hit the two C# writer bugs and are only checked by value. About 4,700 damaged files have the same outcome or output hash as in C#, except those that C# can't finish (29) or that hit the shared-modifier bug, which are checked for an error or by value. Another 300 random changes to each .fxr fixture check for panics, writing errors and memory (2 MB + 64 times the file's size). Also: 150+ curves with evaluation compared by bits, the schema (a subset by value, the whole file by hash), and named values with edits for DS3, ER, AC6 and NR. The fixtures are 1.6 MB of the crate's 2 MB, which the other two modules need to know.

## Unverified

- No real game files were available: all fixtures are effects made up with the C# library. The shared blocks, unused words and left-over offsets were set by reflection to follow what the reader and writer expect. A round trip of every game's .fxr files should be run, in particular for the limits (512 deep, 8 times the size).
- Named values (views) have no fixture for SDT, and only for 11 types of action; the layouts of all types are covered by the hash of the whole schema.
- The test of the whole schema passes without checking anything if src/Smithbox.Data isn't checked out. It did run here.
- The sign of a NaN isn't compared for curves, only that it is one.
- Big-endian files don't exist: C# always reads and writes this format as little-endian, and so does Rust.
- The reader has no asserts, so 'Ignore asserts' changes nothing; the magic and version are always checked, as in C#.
- Only built and tested on Linux x64.
