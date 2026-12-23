# Check: fx-model, the older games

What the agent that checked the models of DLSE (DES, DS2, DS2S) and FXR1 (DS1, DS1R, BB) reported. The model of FXR3 and what all formats share is checked apart from this.

No fault was found in the bytes that an edit writes, nor in what is shown of an effect. The faults were in undoing, in the comparison that merging uses, and in reading back a file with left-overs from memory.

## Found and fixed

- **Where:** fxr1/snapshot.rs **Problem:** A new operator gives an exit another node. If the effect was then put back from a clone, as undoing a change of structure does, the node wasn't there any more. Doing the change of the exit again failed with "no such item", after a part of it was done. **Fix:** Restoring adds the places that are missing. Tests: an_operator_is_changed_again_in_an_effect_from_before, changes_are_undone_and_redone.
- **Where:** fxr1/mod.rs, `restore_file` **Problem:** It refused a file of DS1R whose left-overs from memory aren't the usual ones. Such a file can only be read when asserts are ignored, but once it was open, its own bytes couldn't be put back. DLSE already ignores asserts here. **Fix:** So does FXR1. Test: a_file_with_other_garbage_is_put_back.
- **Where:** fxr1/details.rs, the comparison **Problem:** It didn't see these changes, and neither does C#, so a mod's edit could be lost in a merge:
  - the unknown numbers in the header of a file
  - an empty place in the list of roots
  - the contents of a node of an unknown type
  - what is in a condition, or is wrapped as a value, and isn't one
  - all that is in the node beside a sequence of the types 91 and 95
  - four numbers of action data (`DS1R_Unk0` of type 40, `DS1R_Unk12` of 59, `DS1R_Unk2` of 66, `DS1R_Unk8B` of 108) in files of DS1. C# only shows them for DS1R, but a file of DS1 has them too.

  **Fix:** They have lines of their own, named in [fx-model.md](fx-model.md). Tests: compares_every_field_of_nodes, compares_every_field_of_records, an_empty_place_in_the_list_of_roots_is_compared.
- **Where:** fxr1/templates.rs **Problem:** If an action couldn't be read for a template, its type was still listed, with a count of 0. **Fix:** It isn't listed. Test: a_damaged_action_is_no_template.
- **Where:** The code and the tests of both formats **Problem:** The two were written apart and had many helpers twice. **Fix:** `older.rs`, `tests/fx_model_older/` and `VisualFxModelOlder.cs` have them once. The fixtures that weren't changed on purpose are the same after that.
- **Where:** The fixtures of FXR1 **Problem:** They were 579 KB, and the crate may only have 2 MB. **Fix:** They are 330 KB. The tests build the actions of the schema themselves from a few stored values, and check that the file is the one that C# made. The random effects are the first ones that are small. All fixtures together have the same types of nodes, fields, action data and modifiers as before. Of the 36 random ones, 8 have several roots, where it was 17.
- **Where:** fx-model.md **Problem:** It said that a change of structure is undone with the bytes of the file, after which all ids are new. **Fix:** A clone from before it does that and keeps the ids, which the edits package needs.

## Found and left

- What the comparison still doesn't see:
  - In both formats: the ids of effects.
  - In DLSE: the versions of classes, and which negative number an exit has that ends the effect.
  - In FXR1: the byte order and width of a file, how many values of BB are packed, left-overs from memory, whether two places have the same object or two equal ones, and which node a list of roots has a second time.

  C# doesn't see them either. None of them is known to change what an effect looks like.
- When `change_type` of DLSE turns a colour into a sequence, the colour keeps the version of its class. C# makes a new one. The numbers are the same. This is from reading the code.
- An effect of FXR1 can have an item below itself, if its file is damaged. What walks through the items has to remember those it has seen.
- `place` gives only the first place of an item that is in several. `states` gives those of the first root, if a file has several. The others are found through the nodes.
- `usage::resources` doesn't have textures that are wrapped, as in C#.

## Checked and right

By reading only: each C# file line by line beside the Rust (FfxModel, FfxStructure, FfxResources, FfxEffectFile, Fxr1Model, Fxr1Structure). Besides the differences that the author names, only those above were found.

By tests that stay in the crate:

- Undo and redo as the edits package will do it: up to 40 changes of values, exits and structure in any order, in 30 random effects of each format. Values and exits are undone with snapshots, the structure with clones. All of it is undone and redone twice. The bytes, the ids and the texts are the same at each step.
- The first two of every kind of field in 17 files are changed, one at a time, in all of the file's structure as sb-fx has it. The comparison shows each of them, or it is one of the exceptions above.
- The author's tests all pass, with the helpers they share now and with the smaller fixtures.
- C# still has each fault that the author names: the generator, which fails otherwise, ran through.

- 19 deliberate faults in the Rust, one at a time, mostly in what is new or shared: 18 were found. The other one, an empty place in the list of roots that the comparison doesn't tell, is found by a new test, an_empty_place_in_the_list_of_roots_is_compared.

## Not verified

The check was cut short, so these were planned and not done:

- The generators with other random numbers than those of the fixtures, and with larger effects.
- Damaged files beyond the author's tests, and those tests in a release build.
- How long reading takes, for the bank that reads thousands of effects. From reading the code: `usage` goes through an effect twice, and describes every value in full for it. That is in `usage.rs`, which both halves use.

Also:

- No real game file was available, as the author says.
- Tested on Linux x64 only.
