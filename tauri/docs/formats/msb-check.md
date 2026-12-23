# Check: msb (the engine, Elden Ring) and sb-fields

What the agent that checked it reported. The author's report is `msb.md`.

## Found and fixed

- **Where:** sb-msb, lists and references stored in 16 bits **Problem:** The Rust cut a count or index that is too large, as C# does. A region with 32,768 values in UnkA, or a patrol route to region 32,768, was saved as a file that means something else, without a message **Fixed:** Writing fails and says why. Only through the macros: a hook that calls `write_list` or `FileIndex::from_index` itself has to call `cx.check_count` or `cx.check_index` first. Test: `refuses_what_can_not_be_stored`
- **Where:** sb-fields, types built at run time **Problem:** Two types with the same name counted as the same, whatever their fields. Two versions of a param would have been copied and compared by position, so one field's value could land in another **Fixed:** The names of the fields must match too. `assign` refuses otherwise, `diff` gives the whole objects, `copy_matching` goes by name. Test: `types_with_other_fields_are_not_the_same`
- **Where:** sb-fields, `FieldType::parse` **Problem:** `1,5` was refused in a float field, where ImGui turns a comma into a point. Full-width digits were refused, which ImGui also takes. `-0` was refused for unsigned numbers, which .NET takes **Fixed:** All three are accepted. In a vector the comma still separates. Test: `parses_numbers_like_the_input_fields`
- **Where:** sb-fields, `parse` and `from_json` **Problem:** `1e39` for a float silently became infinity, though `set` refuses that **Fixed:** Refused. Infinity can still be written as `inf`, or `"Infinity"` in JSON
- **Where:** sb-fields, lists in lists of types built at run time **Problem:** Items could be read and set, but not added or removed **Fixed:** They can. Test: `edits_lists_in_lists_of_run_time_types`
- **Where:** sb-msb fixtures **Problem:** No fixture had entries of different kinds mixed in the file, because C# can't write one. The order in which duplicate names are numbered depends on it **Fixed:** `er/shuffled.msb` and what C# makes of it. No fault was found. The existing fixtures are byte for byte the same after generating again
- **Where:** `msb.md` **Problem:** A deliberate difference was missing: C# finds the regions of a composite shape by exact case only and fails otherwise. The Rust finds them in any case, like other names **Fixed:** Added

## Found and left

- Offsets above 32 bits: C# cuts them and reads from elsewhere, the Rust refuses. The test excuses every error that names such a number. In the large comparison below all 3,040 excused files were reads at such an offset, so nothing else was hidden there.
- `diff` includes the index fields that some games show beside a name. The C# comparison with vanilla (`MsbDiff.IsIndexField`) leaves them out, because inserting an entry changes them all. Elden Ring has none. The Map Editor has to leave them out for the others.
- `parse` is stricter than ImGui, which takes `12abc` as 12 and `1.9` as 1 in an int field, and wraps a number too large for a short or sbyte. All of these are errors here. It also takes `NaN` and `inf`, which ImGui doesn't let you type.
- A param's byte arrays (`dummy8`) have their own text form in the Param Editor (`ParamUtils`). `parse` has no text for arrays, so the param provider must do that, as well as FXR ids and the "clamp out-of-range numbers" setting.
- Floats are shown in full (`0.1`, `0.0000005`). The Map Editor shows 3 to 6 decimals, so small values look like 0 there. This is better and wasn't changed.
- Reading allows text of four times the size of the file. That is only reached if many entries share one long text, which was not seen in anything C# writes.

## Checked and right

- By hand, C# beside the generated Rust, reading and writing apart, for all of Elden Ring: 5 kinds of model, 12 of event, 39 of region, 3 of route and 8 of part, with every struct in them. Order, types, signs, constants, padding, defaults, list order, references, attributes and which blocks exist all match. The generator dropped nothing.
- The file header, the param headers, `Shape.cs` and the name functions of `MSB.cs`, including the numbering of duplicates and blank names.
- 48,000 changed maps against C#, half with asserts ignored, made from four fixtures: other offsets in the tables of entries, blocks copied elsewhere, odd numbers and single bytes. Both failed or both wrote the same bytes, but for the offsets above. Nothing panicked or hung. 17,974 were unreadable or unwritable in C#. This used a scratch generator that isn't in the repository.
- Paths, `walk` and `diff` against `MsbDiff`: the same depth, lists of other lengths differ as a whole, NaN equals NaN and 0 equals -0.
- The order of fields is that of the C# property editor (by metadata token).

## Not verified

- No real map. Whether C# keeps every byte of one is unknown too.
- What ImGui accepts was taken from knowledge of its source, not tried: the C# program can't be run here.
- The generator `MsbTables` was checked only through its output for Elden Ring, not for other games.
- Types built at run time were tested with small made-up ones. No param row or Havok object uses them yet.
- Only run on Linux x64.
