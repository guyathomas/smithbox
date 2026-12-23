# Check: fx-model, the core and FXR3

A second look at [fx-model.md](fx-model.md): what all formats share, and FXR3. DLSE and FXR1 are checked apart from this. No fault was found in what is read, or in the bytes that an edit writes. The faults were in ids, in what the comparison sees, and in what an effect is said to use.

## Found and fixed

- **Where:** src/fx_model/item.rs, `ItemIds` **Problem:** The editor undoes a change of structure by putting back a clone of the effect. The clone had its own count of ids, so the next new item got the id of one that had been undone. All three formats. **Fix:** Clones share the count. Test: undo.rs, for the three formats.
- **Where:** src/fx_model/fxr1/snapshot.rs (of the FXR1 half) **Problem:** A changed operator of a condition is a new node. After undoing back to a clone from before, the snapshot from after it couldn't be put back, so redo failed. **Fix:** The nodes that are missing are added. Test: `fxr1_changes_are_undone_and_done_again`. The check of the FXR1 half found it too and fixed it in its own way. Only one of the two is needed.
- **Where:** src/fx_model/usage.rs **Problem:** `resources` and `targets` followed FxModelUsage for FXR3 too, but the app uses FxUsage there. So values that the file doesn't have counted with their defaults, ids from 99990 on were left out, and the targets had another order. The test only asked that nothing of C#'s was missing. **Fix:** FXR3 has its own way, and the test compares both exactly, for 75 files as every game. `resources` of the largest effect here takes 19 us instead of 310, and `targets` 0.1 instead of 11. Reading the effect takes 35.
- **Where:** src/fx_model/fxr/describe.rs, for `diff` **Problem:** Merging takes two effects for the same if `diff` finds nothing, and it didn't see: words of a property after those of its curve, what is in a property that can't be read, a target state below -1, whether an external value of a condition is there at all, and the version of the file. C# doesn't see them either. **Fix:** They have lines of their own. Test: differences.rs, which changes each value and list of a file, one at a time.
- **Where:** src/fx_model/effect.rs **Problem:** The tree needs the place of an item for every format, but only the types of the formats had `place`. **Fix:** `FxEffect::place`.
- **Where:** the tests **Problem:** 27 deliberate faults in the Rust, one at a time: the tests caught 18. **Fix:** Tests for six of the others: a proxy that plays nothing and a node that isn't one, removing the only key of a curve, a group of changes that fails in the middle, states that are undone after their map is gone, and the bits of a NaN. They are caught now. The other three can't be seen in a file of these fixtures: a constant with keys, which no file can have; a node with more than 20 actions of its own; and a limit in the numbers that changes no text.

## Found and left

- What `diff` doesn't see on purpose: the id of the effect; the header's lists, which saving makes anew; `zero_empty_offsets` and `component_bounds_from_last`; `type_enum_b`; the bounds of curves; which records share data. Nor does it see a value that isn't stored beside one that is stored with its default, one NaN beside another, bool words other than 0 and 1, the unused bits of `type_enum_a`, and the extra word -2 of DS3's Tracer. A change of a scaled curve by the smallest step of a float can also be lost, since it is compared as shown.
- `flatten` takes about 1.2 ms for the largest effect here. That is fine for comparing two effects, but not for all of a game's.
- `resources` of FXR1 takes 0.7 ms for a file of 34 KB, four times as long as reading it, since each record is copied and all its values described. A scan of all effects of DS1 will feel it.
- One action that can't be read leaves an FXR3 effect without any resources, as in C#. In the older formats only that value is left out.
- A list of section 10 that is replaced by the same one still shares its record, where C# makes a new one. Read back, both are the same. The report of the author has this already.

## Checked and right

- Each C# file line by line beside the Rust: FxrModel, FxModelCompare, FxModelUsage, FxCurveOps, FxStateOps, and the actions for nodes, configs, slots, states, fields, properties and values.
- The fixtures are byte-identical after running the author's generator again. Only the last column of effects.txt is changed since, for the usage.
- A scratch copy of the generator, with other random choices everywhere and about 600 to 750 more effects per seed: 300 to 400 damaged ones, and the rest random ones with actions of every type, too short and too long lists, shared modifiers and odd conditions. 16 seeds were compared in full, the last four after the fixes. All matched but for the shared lists named above.
- Numbers as text: 700,043 of them, each in the three ways, are as .NET writes them.
- Undo for the three formats: values with snapshots and structure with clones, undone and done again twice in order, comparing bytes, ids, places and contents after each step. 44 random sequences for each of the 12 effects.
- An item has one id and one place, and all that the tree lists can be found by it.

## Not verified

- No real game files were available.
- Damaged effects were only read, shown, compared and edited in the test build, which is optimised and checks for overflow. A release build wasn't tried, nor curves, modifiers and states with extreme numbers beyond those that the random effects have.
- Five seeds ended early, because the C# app crashes on a damaged file with a node that contains itself. What it makes of those files can't be compared.
- The work was cut short. About 20 more faults were planned for the parts above, and code that could be simpler was only looked for while reading.
- Whether the interface has all that it needs from the model: only the core of the editor (ed-fx) used it when this was written.
- Tested on Linux x64 only.
