# Check: fxr3

What the agent that checked it reported. No fault was found in reading or in the bytes written.

## Found and fixed

- **Where:** src/fxr3/write.rs **Problem:** Values that the format can't hold were changed or dropped without a message: a condition's operator or unk1 above 3, a property function above 15 (it ran into the loop bit), and modifiers on the properties of modifiers. C# does the same. **Fix:** Writing fails and says which value it is. Nothing that was read from a file is affected. The header's lists in version 4 are still left out quietly, since the C# editor fills them in for DS3 too. Test: values_that_can_not_be_stored_fail.
- **Where:** src/fxr3/curve.rs, encode_into **Problem:** A curve whose old bounds have the wrong number of components was refused, even when the bounds are recomputed or not stored at all. C# accepts it. An editor that changes the type of a curve would have run into this. **Fix:** Bounds are only checked when they are stored. Test: bounds_that_are_not_stored_do_not_matter.
- **Where:** src/fxr3/curve.rs, encode_into **Problem:** A curve with an unknown function emptied the property's fields, as in C#. Decoding never makes such a curve. **Fix:** It is an error, and the property stays as it was. Test: incomplete_curves_are_not_stored.
- **Where:** tests and Fxr3Fixtures.cs **Problem:** Eight single changes to the Rust passed every test. These had no cover: values and bounds that are NaN, bounds of 0 and -0, duration in same_shape, curves without bounds, keyframes added to a converted curve, resource IDs that end in .5, the extra word of DS3's Tracer in other games, and offsets that lead to modifiers that were removed. **Fix:** New fixtures odd_curves, added_keyframes, odd_names, bounds_nan, mixed_* and edits_more (up to five edits after each other). All eight are caught now. The older fixtures are byte-identical after regenerating.

## Found and left

- The fixtures of fxr3 are 1.7 MB and those of all of sb-fx 3.5 MB, over the limit of about 2 MB for a crate. fxr3 alone is under it. The largest are curves.json, schema.json and schema.txt.
- JSON has no NaN or infinity. A curve with one becomes null in JSON and can't be read back, so the interface needs another form for them, or has to send a property's raw fields. Effects themselves are safe: their fields are raw words.
- serde_json stops at 128 levels, so an effect with nodes more than about 60 deep can be opened and saved, but not read back from JSON.
- An effect that is replaced by one from JSON is written with other bytes, as the author says. The interface should send edits, not whole effects.
- As in C#, a save writes fixed values over what the reader ignores: the header's 0x08, 0x14, 0x68 and 0x6C (and 0x88 in version 5), padding in the records, the unused bits of a property's type, and the upper bits of a condition's flags. Only real files can show if any of these are used.

## Checked and right

- Each C# file line by line beside the Rust: reading, writing, helpers, curves, evaluation, schema, views, conversions, and the application's FxClone.
- Both C# writer bugs are as reported: a shortened shared block overwrites what follows, and a modifier stored twice gets no fields for its second record. C# reads all 631 files that Rust writes for such edits, with the right values.
- The report says that the bytes are the same wherever C# did no harm. That isn't quite so: if the shortened block is the last one, C# leaves the rest of the old copy in the padding after the fields, and Rust has 0 there. No record points at it. The generator clears that padding before it hashes a file in edits_more.
- Correcting them doesn't change unedited files: in all files here that C# writes correctly, the bytes are the same.
- The limits (512 deep, 8 times the size) were only reached by files made to be damaged.
- The reader has no asserts, so "Ignore asserts" changes nothing.

Beyond the crate's own tests, a scratch copy of the generator ran with five seeds. The Rust was the author's, except for the last seed's effects, edits and named values, which also ran after the fixes above:

- About 40 random effects per seed with shared blocks, unused words, left-over offsets and shared modifiers, in all games.
- Edits: 24 of each kind and 150 sequences of up to six for most files, about 17,000 per seed.
- Damaged files: about 31,000 per seed, with up to four 32-bit values changed at once in four of the seeds.
- Named values and edits for every action of the whole schema in all five games, SDT included.

All matched. One damaged file was "unwritable" in C# only because the generator limits its memory; run alone, C# writes the same bytes.

## Not verified

- No real game file was available. All effects are made up, with shared blocks set by reflection.
- The author's whole_schema test passes without checking anything when src/Smithbox.Data/Assets/FXR isn't checked out. It wasn't in this worktree at first. With it, the test passes.
- The sign of a NaN isn't compared for curves.
- Tested on Linux x64 only.
