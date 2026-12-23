# Port: fx-model

One model over the effect files of every game, which the effect windows work on. Each format has its own section here. The first also has what all of them share.

- [The core and FXR3](#the-core-and-fxr3): DS3, SDT, ER, AC6, NR. Done.
- [DLSE](#dlse): DES, DS2, DS2S. Done.
- [FXR1](#fxr1): DS1, DS1R, BB. Done.

## The core and FXR3

### Crate

sb-fxmodel (module fx_model). C#: `src/Smithbox.Program/Editors/FX Editor/`.

| Files | What |
|---|---|
| `effect.rs` | `FxEffect`, the enum over the formats, and the internal trait `Model` that each of them implements |
| `types.rs` | What reading gives: plain structs that serialise |
| `item.rs` | `ItemId` and the tree of ids of FXR nodes |
| `fxr/` | FXR3: `places` (where an id is), `describe` and `values` (reading, and changing values), `snapshot`, `change` (nodes, configs, actions, modifiers), `states` |
| `compare.rs`, `usage.rs`, `dotnet.rs` | Comparison, what an effect uses, numbers as .NET writes them |
| `curves.rs`, `modifiers.rs` | The curve editor's changes, on `FxrCurve` and `FxrModifier` only |
| `dlse/` | See [DLSE](#dlse) |
| `fxr1/` | See [FXR1](#fxr1) |

### Ported

- Model/FxModel.cs: all interfaces, as the structs of `types.rs` and the methods of `FxEffect`
- Model/FxrModel.cs: all adapters, `SlotsFor`, `CurveEquals` (`curves::is_same`), snapshots
- Model/FxModelCompare.cs: `flatten` and `diff`
- Model/FxModelUsage.cs: `usage::{actions, targets, resources}`. For FXR3 the last two are those of Framework/FxUsage.cs (`Targets`, `ResourceNames`), which is what the app uses for it
- Curves/FxCurveOps.cs: all of it, in `curves` and `modifiers`
- What these do to an FXR, as methods of `FxrEffect`: Framework/FxStateOps.cs (`Add`, `Duplicate`, `Delete`, `Swap`), Actions/FxNodeListAction, FxNodeMoveAction, FxNodeSpliceAction, FxConfigListAction, FxReplaceActionAction, FxStatesAction, FxEditFieldAction, FxEditPropertyAction, FxEditValueAction and the padding of FxSetSlotAction

### Not ported

- **Item:** `Adapt(object)`, `Source` and the caches of adapters. **Reason:** An item is found by its id.
- **Item:** The rest of FxStateOps, FxNodeOps and FxSlotOps (what a new condition or an operand of another type starts with, fitting state maps to an effect they are pasted into, checks, labels). **Reason:** They belong to the edits and to the windows, and need nothing from here but `fxr()`, `edit_action` and `edit_exit`.
- **Item:** The undo stack and the mark that a file is changed. **Reason:** They belong to the edits package. Everything that changes an effect gives what undoes it.
- **Item:** The rest of Framework/FxUsage.cs (the scan of all effects, who plays an effect, examples of actions), and Framework/FxCompare.cs, which compares the raw words of two FXR3 files. **Reason:** They belong to the edits and to the windows.
- **Item:** Resources of FXR3 with their texture types. **Reason:** `sb_fx::Fxr::resources` has them. `usage::resources` gives the names for every format.

### C# bugs

- **Where:** FxrActionView.GetValue (SoulsFormats) **Problem:** The switch over the field's type gives a float for every type, so an int from 16,777,216 on is shown rounded: 123456789 as 123456792. The comparison doesn't see a change between two that round to the same, and typing the number that is shown counts as no change. **Handled by:** sb-fx already gives it exactly, so the model does too.
- **Where:** FxModelCompare, which merging uses to tell whether two effects are the same **Problem:** It doesn't see these changes, so a mod's edit can be lost: raw words of more than nine digits (as G9), the keyframes of ComponentHermite, modifiers on curves, an action's unk02 to unk04, a condition's unk1, a target state below -1, the value of an operand of an unknown type and whether an external value is there at all, words of a property after those of its curve, which words an unreadable one has, the version of the file, and in DLSE and FXR1 the factor and the inner value of a wrapped one, which is written as `argument -1 ()`. **Handled by:** All of them are written. See the differences below for how.
- **Where:** FxCurveOps, Convert and AddKey **Problem:** A looping curve whose only keyframe is at 0 is NaN when it is evaluated, and the NaN is stored in the new constant or key. **Handled by:** It is evaluated without the loop.
- **Where:** FxCurveOps.Convert, from a looping ComponentHermite **Problem:** The last keyframe gets the value of the first, since the end of a loop is its start. **Handled by:** Evaluated without the loop, so each keyframe keeps its value.
- **Where:** FxCurveOps.Convert, to ComponentHermite **Problem:** Throws for a curve without keyframes. **Handled by:** Each component gets one keyframe at 0.
- **Where:** FxModelUsage.Resources and FxUsage.ResourceNames **Problem:** The first action that can't be read ends the scan, though their comments say that it can't. **Handled by:** In the older formats only that value is left out. For FXR3 it is kept: such an effect has no resources.
- **Where:** FxStatesAction and FxReplaceActionAction **Problem:** Undo puts back copies that have lost how the file stored them, so a file whose records share data isn't the same after it. **Handled by:** What is put back is the item itself.
- **Where:** FxrNamedValue.SetCurve **Problem:** If it fails, the action can be left with properties that were added to reach the one to change. **Handled by:** An action stays as it was if a change of it fails.

### Deliberate differences

- `ComponentHermite [0] to 1 [2] 0:1 in 0 out 0 1:2 in 0 out 0`: after what C# has, the comparison writes the length and, for each component, its count of keyframes and the keyframes. A wrapped value is `inner * factor`, and a call `call 123` with the type of what it calls, which C# means to write but doesn't reach. What has no line in C# has its own: `Root/Header` (version and minor of the file); `.../Header` (unk02, unk03, unk04), `.../3 name/Modifiers` and `.../3 name/Stored` (all words of a property that has others than its curve) of an action; `.../Exit 0/Unknown`, `/Target`, `/Left` and `/Right` of an exit.
- Bounds of a curve and `type_enum_b` aren't compared, as in C#: they follow from the rest in the games' files. [fx-model-check.md](fx-model-check.md) lists everything that isn't compared.
- An exit of FXR3 is changed as a whole with `edit_exit`. The setters that are the same for all formats fail for it, as C# has no `IFxEditableTransition` for it either, and `is_editable` says so.
- A config that is inserted before others moves the indices of those in the state map. C# only adds at the end, where nothing moves. The same goes for a state that is inserted before others.
- Setting a raw word takes exactly one number. C# ignores others.
- Nodes more than 512 deep are refused, as sb-fx can't write them.
- Which section 10 lists share their numbers is known by action and index (see [fxr3.md](fxr3.md)). After `replace_action` a list that is the same still shares, where C# has a new one. The values are the same.
- The texts of errors, in `(unreadable: ...)` too, are other ones than in C#.

### Api

```
FxEffect { Fxr(FxrEffect), Dlse(DlseEffect), Fxr1(Fxr1Effect) }          // From<each>
  format, effect_id, set_effect_id
  root -> Option<ItemId>, states -> Vec<FxState>, variants -> Vec<FxVariant>
  kind_of(id), place(id), node(id), config(id), action(id), state(id), exit(id)     // None if there is no such item
  values(action), value(action, path), find_value(action, name) -> Option<ValuePath>
  set_numbers(action, path, &[f64]), set_curve(action, path, &FxrCurve), set_list(action, path, &[i32])
  set_exit_target(exit, state), set_exit_operator(exit, part, op), set_exit_constant(exit, part, value), set_exit_argument(exit, part, index, unknown)
  snapshot(id) -> Option<Snapshot>, restore(&Snapshot)                   // an action or exit
  update_lists(), to_bytes(), restore_file(bytes)
ValuePath { index, inner }                                               // From<usize>; inner: how many Wrapped to go into

FxrEffect::new(fxr, Arc<FxrSchema>, game), from_bytes(bytes, schema, game)
  fxr, schema, game, node_ids, place(id) -> Option<Place { kind, parent, index }>
  node, config, action, state, exit (id) -> Option<&Fxr...>
  insert_node(parent, index, node) -> (ItemId, FxrChange), remove_node(id), move_node(id, parent, index), replace_node(id, nodes) -> (Vec<ItemId>, FxrChange)
  insert_config(node, index, config), remove_config(id)
  insert_actions(owner, index, actions), remove_actions(owner, index, count)   // owner: a node or config
  replace_action(id, &contents), edit_action(id, |&mut FxrAction|), edit_property(action, path, |&mut FxrProperty|), edit_modifier(action, path, index, |&mut FxrModifier|)
  insert_state(index, state), add_state(), duplicate_state(id), remove_state(id), swap_states(a, b), replace_state(id, &contents)
  insert_exit(state, index, exit), remove_exit(id), move_exit(id, index), edit_exit(id, |&mut FxrStateCondition|)
  apply(FxrChange) -> Result<FxrChange>                                  // undo, which gives the redo
FxrChange::group(undos)                                                  // several as one, in the order they were made

flatten(&effect) -> IndexMap<key, text>, diff(&a, &b) -> Vec<FxDifference { key, a, b }>
usage::{actions, targets, resources}
curves::{functions, is_keyed, is_same, convert, value, normalize, keys, keys_mut, add_key, remove_key, sort_keys, to_editable, to_display}
modifiers::{modifier_types, modifier_name, is_random, create_modifier, ranges, set_range, seeds, set_seed, external_id, set_external_id}
```

- All edits of values are undone with a `Snapshot` taken before. It has the whole action, padding included, and which other actions share its modifiers. To redo, take one after the change too.
- A clone of an effect has the same ids, snapshots fit both, and no new item of either gets an id that the other has given. So in every format a change of structure can be undone by putting back a clone from before it, and changes of values before and after it with their snapshots.
- Each change of structure gives an `FxrChange`. `apply` undoes it: items come back with their old ids, and the file with its old bytes. Changes have to be undone in the opposite order; one that no longer fits is an error and changes nothing.
- An empty slot of a config is `FxrAction::default()`. Setting a slot is `insert_actions` for the padding, then `replace_action`, as one `group`.
- A copy that is added next to its original has to be made with `as_new()`, a new record for the writer. `replace_action` and `replace_state` do that themselves.
- `Arc::make_mut` on a modifier in `edit_action` or `edit_property` ends its sharing. `edit_modifier` changes it for all that share it, as C# does.
- Curves have to be decoded with the display factors in mind: tangents of Hermite curves are angles, which `to_editable` puts back as stored, as in C#.

### Tests

54 tests: 51 in `tests/fx_model.rs` and 3 beside the code. `tauri/parity-app/Generators/VisualFxModel.cs` makes the fixtures (21 files, 140 KB). Both sides make the same random edits from the same seeds, so mostly hashes are stored; three effects, one comparison and all operations on one curve of each function are there in full.

- Reading: the 75 effects of sb-fx, each as every game, with all that the model tells of them, the text of the comparison the order of the actions, and which effects, textures and models it uses
- Values: every value of all 372 actions of the schema in every game that has them, 60 random actions without a fitting layout, and 128 rounds of edits in the files. The model and the bytes are compared after them, and both are the first ones again after `restore`
- Structure: 40 rounds of 20 changes of nodes, configs and actions, and 40 of 14 changes of states, compared with the bytes that the C# actions give. Each is undone and done again twice, step by step, comparing bytes, ids and places. The same without C# for files whose records share data
- Curves: every operation on 392 random curves; modifiers of every type, game and number of components
- Undo as the editor does it, for the three formats: values with snapshots and structure with the effect as it was, undone and done again twice, and then other changes, whose items have to have new ids
- The comparison finds a change of each value and list that a file stores, one at a time, in 6 files and 2 random actions. What it may miss is named in the test
- 900 damaged files are read, shown, compared and edited without a panic
- 30 deliberate mistakes in the Rust code, one at a time: the tests found 24. Tests were added for five of the others. The last one was the text `(shared)`, which FXR3 can't have

### Unverified

- No real game files were available. The effects are those that sb-fx made up with the C# library.
- What C# rounds or leaves out (the first five of its bugs) is only tested in Rust.
- `(shared)`, calls, variants, nodes with their own states and resource lists can't occur in FXR3. Variants, calls and resource lists are tested with DLSE, and `(shared)`, calls and nodes with their own states with FXR1. The texts of the values and conditions that only the older formats have are tested one by one.
- NaN becomes `null` in the JSON for the interface, as serde_json has no other way.
- Only built and tested on Linux x64.

## DLSE

DES, DS2 and DS2S. An effect has no nodes but the root. Its actions are in its states, and can call more actions and other effects. The effect's own two lists of values are shown as two actions of the root, with the types -1 and -2. A file of DES can hold several whole effects, the variants.

### Crate

`src/fx_model/dlse/`:

| Files | What |
|---|---|
| `mod.rs` | `DlseEffect`, and what it does for `FxEffect` |
| `ids.rs`, `walk.rs` | The ids, in the shape of the file, and the way from an id to its item; everything that a file has, in calls and wrapped values too |
| `describe.rs`, `values.rs`, `exits.rs` | What is shown of the items, the values and the conditions |
| `edit.rs`, `snapshot.rs` | Changes of values, and what undoes them |
| `structure.rs`, `convert.rs`, `templates.rs` | Changes of structure, values of another type, and what new actions and exits start as |
| `references.rs` | The lists of what an effect refers to, the ids of effects, and calls to another effect |
| `../older.rs` | What DLSE and FXR1 have in common: descriptions from the schema, numbers, sequences as curves, the parts of conditions, and the counts of the templates |

### Ported

- Model/FfxModel.cs: all adapters, with the changes they can make
- Model/FfxStructure.cs: all of it but `Family`, which is part of `can_change_type`
- Model/FfxResources.cs: `AppendMissing` (`complete_lists`, which `update_lists` calls)
- Model/FfxEffectFile.cs, for DLSE: `GetId`, `SetId`, `Signature`, `RetargetCalls`, `Stem`

### Not ported

- **Item:** `FfxEffectFile.CalledIds`. **Reason:** `usage::targets` has them.
- **Item:** `FfxEffectFile.Copy`, and `FfxStructure.Snapshot` and `Restore`. **Reason:** They are `Clone`, `to_bytes` and `restore_file`.
- **Item:** `FfxEffectFile.Read`, `Write` and `FormatOf`. **Reason:** Each format has its own `from_bytes`, and `FxEffect` knows its format.
- **Item:** What is about FXR1 in FfxEffectFile.cs. **Reason:** It belongs to the FXR1 part. `references.rs` has only DLSE in it, so nothing is shared.

### C# bugs

The generator fails if C# no longer has one of those that are handled in another way here.

- **Where:** FfxActionAdapter.Snapshot **Problem:** It doesn't have what a wrapped value (types 82 and 84) has inside, so undo leaves such a change as it is. The windows of C# don't change those values, so it doesn't show there. **Handled by:** The snapshot has the values themselves.
- **Where:** FfxValueAdapter.SetCurve, on sequences of ints (5 and 6) **Problem:** The curve has floats, so a change of one key rounds every int of the sequence from 16,777,217 on. Undo leaves them rounded. **Handled by:** A key that shows the same number keeps its int, and undo is exact.
- **Where:** FfxStructure.ChangeType **Problem:** Ints of that size are rounded here too. **Handled by:** They aren't converted.
- **Where:** FfxStructure.ChangeType in DES **Problem:** A number that only DS2 has as a type is accepted, and the file can't be read again. **Handled by:** It is refused.
- **Where:** FfxEffectFile.RetargetCalls and CalledIds **Problem:** They don't look into wrapped values, so after an effect is copied to another ID, such a call still goes to the old one. **Handled by:** `retarget_calls` changes them too.
- **Where:** FfxEffectAdapter.Adapt **Problem:** The adapters are kept by the object, and a call has two: the action it calls, and the value it is. Which one is found depends on whether the values were read before. **Handled by:** The value has no id of its own. It is found by its action and index.
- **Where:** FfxModel.Adapt, for a file whose effects hold effects themselves, or that holds none **Problem:** It throws when the states or the root are asked for. **Handled by:** The innermost effects are the variants. A file without any has no root.
- **Where:** FxModelCompare, which merging uses **Problem:** Besides calls and wrapped values (see the core), it doesn't see the unknown number of a list of values, what a file with several effects stores beside each, large ints of sequences, and pairs of ints (79) of more than nine digits. **Handled by:** They have lines of their own. See the next section.
- **Where:** FfxValueAdapter.Resource **Problem:** Type 41 is taken for a model in DES too, where it is a reference to an argument. **Handled by:** Kept. It is not a number there, so nothing comes of it.
- **Where:** FfxStructure.AllActions and FxModelUsage.Resources **Problem:** The first misses calls that are wrapped, the second textures that are. **Handled by:** Kept. It only matters for the counts of the templates and for what is suggested.
- **Where:** FfxStructure.CanChangeType in DES **Problem:** Types 3 and 5 are stored in the same way, so neither can be changed to the other. **Handled by:** Kept.

### Deliberate differences

- The comparison has these lines that C# doesn't: `.../Header`, the unknown number of the list of an action; `.../3 name/Exact`, the ints of a value if one of them is shown rounded; and `Variant 0/Root/Variant`, the unknown number and the hash beside an effect. The class versions, the ids of the effects, and which negative number an exit has that ends the effect aren't compared, as in C#. A test changes the first two of every kind of field in a file, one at a time, and finds no other that the comparison misses.
- What C# ignores is an error: another count of numbers, a curve of another function, loop or number of components, an operator or an argument for a part that has none, and a target that isn't there.
- Everything can be done with all effects of a file, by the id of the state or root. In C# the caller picks the effect.
- `is_call_list` is also true for a call to an action in the effect's own lists. The tree of C# doesn't look there. Calls in the lists themselves, and in what an effect is called with, can't be added or removed, as in C#.
- What is inserted is written and read back first. So it has the versions and types of the format, and is refused if the format can't have it or the file would be nested too deeply. Then the effect stays as it was.
- The setters keep a number whose shown value stays the same, bit for bit.

### Api

```
DlseEffect::new(file, Arc<FfxSchema>, game), from_bytes(bytes, schema, game)
  file, schema, game, signature, file_stem(id)
  place(id) -> Option<Place>                                             // of a call: the index of the value that is the call
  state(id), exit(id), action(id), params(id), call(id) -> Option<&...>
  add_state(root), duplicate_state(id), remove_state(id), swap_states(a, b), exits_into(state) -> usize
  insert_exit(state, index, Trigger), duplicate_exit(id), remove_exit(id)
  insert_action(state, index, Action), insert_call(action, index, Param), is_call_list(action)
  duplicate_action(id), remove_action(id), move_action(id, to)           // actions of states, and calls in call lists
  type_choices(action, index) -> Vec<FxFileType>, can_change_type(action, index, type), change_type(action, index, type)
  complete_lists() -> usize, retarget_calls(from, to) -> usize
DlseTemplates::new(format), add(&FfxDlse), actions() -> IndexMap<type, count>, new_action(type), new_exit(), exit_count()
```

- What adds an item gives its id. All other items keep theirs.
- A change of structure is undone with a clone from before it. That has the same ids, so the snapshots of changes before it fit again. To redo it, put back a clone from after it. `to_bytes` and `restore_file` also undo it, but then all ids are new.
- `restore_file` also reads what can only be read when asserts are ignored, since the file may have been opened so. `from_bytes` doesn't: use `FfxDlse::from_bytes_with` and `new` for that.
- A snapshot of an action doesn't have the actions that it calls. They have their own.
- The numbers of types are those of the file: DES has its own.
- Call `update_lists` before saving. It only adds, since the lists of the games' files often have more than the effect uses.
- Templates are made of all effects of a game, which takes a while. Make them once.

### Tests

`tests/fx_model_dlse.rs`: 28 tests, with what FXR1 needs too in `tests/fx_model_older/`. `tauri/parity-app/Generators/VisualFxModelDlse.cs` makes the fixtures (17 files, 100 KB), mostly hashes. Build it with `-p:Only=VisualFxModel*`.

- Reading: 126 effects of sb-fx and 40 random ones, each as every game: all that the model tells, the comparison, and what they use. Three random ones are there in full. The random effects have every type of value, calls in calls and in wrapped values, conditions up to six levels deep, and three variants in some
- Values: all 237 layouts of actions of the three games with random contents, each with a change of every value and with eight random ones, and up to 48 changes of values and exits in each of the files. The model and the bytes are those of C#. After `restore` the bytes are the first ones again, and all ids are the same
- Structure: 60 rounds of 24 changes of every kind, compared with C# by bytes after each step. The items that stay keep their ids and contents. Every type changed to every other. Templates of all files together
- Changes of values and of structure in any order, undone and redone twice: the bytes, the ids and the texts are the same at each step
- In nine files, the first two of every kind of field changed, one at a time: the comparison shows it
- Lists on save, new ids and calls to another effect, in every file
- What C# does wrong or can't do, and everything that is refused, only in Rust
- 4,000 damaged files are read, shown, compared, changed and written without a panic
- 85 deliberate mistakes in the Rust code, one at a time: the tests found 76. Tests were added for six of the others, and one was in a check that wasn't needed and is gone. The last two change nothing: a type that no file can have, and a version that would be written anyway

### Unverified

- No real game files were available. The effects are those that sb-fx made up with the C# library, and random ones. The first thing to check with real ones: open an effect of DES, DS2 and DS2S, change a value and a state, save it, and look at it in the game.
- The bytes are compared for what C# does right. For the bugs above there is nothing to compare with.
- A file of DS2 can't hold several effects, as neither C# nor sb-fx can read one.
- Only built and tested on Linux x64.

## FXR1

DS1, DS1R and BB. The root of an effect is a node with states (133), or lists several of them (134). A root also has one or two lists of values, which are shown as its actions, with the types -1 and -2. The other actions are in the states, and their values can call more actions and other effects. In DS1 and DS1R most of an action's values are in two records, the action data and the modifier, which are shown as actions that it calls. BB has none of these. It has containers (141 to 148) below the root, each shown as a node with one action.

An object can be in several places. It is one item then, with one id, and its place is the first.

### Crate

`src/fx_model/fxr1/`:

| Files | What |
|---|---|
| `mod.rs` | `Fxr1Effect`, and what it does for `FxEffect` |
| `index.rs` | The ids, with the item and the place of each. It is made again after each change of structure, and items that are still there keep their ids |
| `describe.rs`, `exits.rs` | What is shown of nodes, states, exits and actions; conditions and their changes |
| `values.rs`, `stored.rs`, `sequence.rs`, `records.rs` | Values: showing and changing them, what each type of node and field holds, sequences as curves, and the names of the fields of records |
| `snapshot.rs`, `details.rs` | What undoes a change of values, and the lines of the comparison that C# doesn't have |
| `structure.rs`, `part.rs`, `templates.rs` | Changes of structure, copies of actions, calls and exits, and what new ones start as |
| `references.rs` | The id of an effect, calls to another effect, and names of files |
| `../older.rs` | What DLSE and FXR1 have in common, see [DLSE](#dlse) |

### Ported

- Model/Fxr1Model.cs: all adapters, with the changes they can make
- Model/Fxr1Structure.cs: all of it. `Clone` is `copy_item` and the functions that duplicate, `Fingerprint` is inside of the templates
- Model/FfxEffectFile.cs, for FXR1: `GetId`, `SetId`, `Signature`, `RetargetCalls`, `Stem`

### Not ported

- **Item:** `Walk`, `Containers`, `OwnerOf`, `CallListOf`, `Snapshot` and `Restore`. **Reason:** They are `Fxr1::walk`, `place`, `is_call_list`, `to_bytes` and `restore_file`.
- **Item:** `FfxEffectFile.CalledIds` and `EffectCalls`. **Reason:** `usage::targets` has them.
- **Item:** `Unk6` of action data 71, which C# shows as a value. **Reason:** It isn't in the files, so a change of it is lost.

### C# bugs

The generator fails if C# no longer has one of those, but for the endless loops, which would end it.

- **Where:** Fxr1Structure.DeleteState **Problem:** If an exit of another root leads to the state, it still does after that, and the effect can't be saved any more. **Handled by:** Those exits end the effect too.
- **Where:** Fxr1Structure.Clone **Problem:** It finds the copy by its number in a walk through the file, after writing and reading it. If two containers have the same action data, that is read twice (see [fxr1.md](fxr1.md)), and the copy is of another object, or it throws. Some files with a container that is in two places get such data when they are written. **Handled by:** Objects are copied directly.
- **Where:** Fxr1ActionAdapter.Snapshot **Problem:** It doesn't have what a wrapped value (82 and 84) has inside, so undo leaves such a change as it is. **Handled by:** The snapshot has the values themselves.
- **Where:** Fxr1ValueAdapter.SetCurve, on sequences of ints **Problem:** The curve has floats, so a change of one key rounds every int of the sequence from 16,777,217 on. **Handled by:** A key that shows the same number keeps its int.
- **Where:** Fxr1ActionAdapter.Calls **Problem:** It doesn't have calls that are wrapped, so the comparison, the usage and the list of actions miss them and all below them. **Handled by:** They are calls like the others.
- **Where:** Fxr1ActionAdapter.Values **Problem:** Values are kept by the node, so if one is in two places of an action, it has the name of the last place in both. **Handled by:** Each place has its own name.
- **Where:** Fxr1Model, for a list with an empty place **Problem:** Showing the effect throws. Reading makes such places in files whose lists lead to themselves. **Handled by:** Such a value isn't stored, and can't be changed.
- **Where:** Wrapped values and conditions that lead to themselves **Problem:** Endless recursion, which ends the app. Only a damaged file has them. This is from reading the code, since it can't be tried without ending the generator. **Handled by:** Values are shown 32 levels deep, conditions 128, with at most 1,024 parts.
- **Where:** FxModelCompare, which merging uses **Problem:** Besides calls and wrapped values (see the core), it doesn't see: the unknown numbers and flags of roots, calls and containers and the records of BB; large ints of sequences, and pairs of ints of more than nine digits; the bounds of the sequences 149 to 152, the unknown number of colours, and the node that 91 and 95 have beside their sequence; that an exit leads to a state of another root, which it writes as `end`; the header of the file, nodes of unknown types, and what is in a condition and isn't one; and four numbers of action data (types 40, 59, 66 and 108) that a DS1 file has, but that C# only shows for DS1R. **Handled by:** They have lines of their own. See the next section.
- **Where:** Numbers that don't fit **Problem:** A byte, and the number of an argument in a condition, keep the low bits of a larger number: 258 is stored as 2. **Handled by:** Kept.
- **Where:** The conditions 138, 139 and 140 **Problem:** They have an argument whose unknown number can be edited, but there is no place for it, so nothing changes. **Handled by:** Kept.
- **Where:** FxModelUsage.Resources **Problem:** It misses textures that are wrapped. **Handled by:** Kept.

### Deliberate differences

- The comparison has these lines that C# doesn't: `.../Header`, the unknown numbers of a node or of the container of an action; `.../3 name/Exact`, the ints of a value if one of them is shown rounded; `.../3 name/Rest`, what a value has besides what is shown; `.../Exit 0/Target`, for a state of another root; `.../Exit 0/Rest`, what is in a condition and isn't one; `Root/File`, the unknown numbers of the file's header; and `.../Rest` of a node of unknown type, or of action data in a DS1 file for the numbers that only show in DS1R. Empty places in the list of roots are in its `Header`.
- The comparison doesn't see: the ids of the effects, the byte order and the width of a file, how many values of BB are packed, left-overs from memory, whether two places have the same object or two equal ones, and which node it is that a list of roots has a second time. A test changes the first two of every kind of field in a file, one at a time, and finds no other.
- What C# ignores is an error: another count of numbers, a curve of another function, loop or number of components, an operator or an argument for a part that has none, and a target that isn't there.
- Everything can be done with all roots of a file, by the id of the state or root. In C# the caller picks the root.
- `Fxr1Part` is a copy that isn't in an effect yet. An exit in it ends the effect until it is given a target. It can only be put into an effect of the same version and width, as others can't have the same objects.
- Templates are for files of one version and width. Adding another is an error.

### Api

```
Fxr1Effect::new(file, Arc<FfxSchema>, game), from_bytes(bytes, schema, game)
  file, schema, game, signature, file_stem(game, id)
  place(id) -> Option<Place>, object(id) -> Option<ObjectId>             // of a call: the index of the value that is the call
  add_state(root), duplicate_state(id), remove_state(id), swap_states(a, b), exits_into(state) -> usize
  copy_item(id) -> Option<Fxr1Part>                                      // an action of a state, a call or an exit
  insert_exit(state, index, &part), duplicate_exit(id), remove_exit(id)
  insert_action(state, index, &part), duplicate_action(id), remove_action(id), move_action(id, to)   // also take calls
  is_call_list(action), insert_call(action, index, &part), duplicate_call(action, index), remove_call(action, index), move_call(action, from, to)
  retarget_calls(from, to) -> usize
Fxr1Templates::new(), add(&Fxr1), actions() -> IndexMap<type, count>, new_action(type) -> Option<Fxr1Part>, new_exit(), exit_count()
```

- What adds an item gives its id. All other items keep theirs.
- A change of structure is undone with a clone from before it. That has the same ids, so the snapshots of changes before it fit again. To redo it, put back a clone from after it. `to_bytes` and `restore_file` also undo it, but then all ids are new.
- A value that several actions have is changed for all of them. A copy has its own.
- A call can be in the lists of several actions. The functions for calls take the action and the index, so they change the list that is meant. Those for actions change the first place.
- A snapshot of an action doesn't have the actions that it calls, nor its records. They have their own.
- `restore_file` also reads what can only be read when asserts are ignored, as for DLSE.
- `restore` refuses a snapshot if the action has other values now, or if the state that the exit led to is gone.
- Templates are made of all effects of a game, which takes a while. Make them once.

### Tests

`tests/fx_model_fxr1.rs`: 50 tests, with what DLSE needs too in `tests/fx_model_older/`. `tauri/parity-app/Generators/VisualFxModelFxr1.cs` makes the fixtures (70 files, 330 KB). Of these, 209 KB are effects, and the rest is mostly hashes. The random effects are the first ones that are small, and the actions of the schema are put together from a few stored values, in C# and in the tests in the same way. Build it with `-p:Only=VisualFxModel*`.

- Reading: 63 effects of sb-fx and 36 random ones, each as every game: all that the model tells, the comparison, and what they use. Three random ones are there in full, and one with every type of node. The random effects have shared objects, wrapped values and calls, nodes with their own states, containers, and several roots in some
- Names: every field of all action data and modifiers of DS1 and DS1R, each with its own number
- Values: every layout of an action in the three games, 556 actions with those they call, and 112 records with random contents, each with a change of every value and with eight random ones, and 24 rounds of changes of a value and an exit in each of the random effects. The model and the bytes are those of C#. After `restore` the bytes are the first ones again, and all ids are the same
- Structure: 58 rounds of 24 changes of every kind, compared with C# by bytes after each step. The items that stay keep their ids and contents. Templates of all files together, and copies put into other effects
- Changes of values and of structure in any order, undone and redone twice: the bytes, the ids and the texts are the same at each step
- In eight files, the first two of every kind of field changed, one at a time: the comparison shows it
- Ids and calls to another effect, in every file
- What C# does wrong or can't do, and everything that is refused, only in Rust
- 990 damaged files, if they can still be read, and 200 effects whose references lead to any other object, are read, shown, compared, changed and written without a panic
- 88 deliberate mistakes in the Rust code, one at a time: the tests found 70. Tests were added for 13 of the others, and four were in code that wasn't needed and is gone. The last one changes nothing: the order in which ids are given


### Unverified

- No real game files were available. The effects are those that sb-fx made up with the C# library, and random ones. The first thing to check with real ones: open an effect of DS1, DS1R and BB, change a value, an exit and a state, save it, and look at it in the game.
- The bytes are compared for what C# does right. For the bugs above there is nothing to compare with.
- Files with empty places in their lists are compared without them, as C# can't show them.
- Only built and tested on Linux x64.
