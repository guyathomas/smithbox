# Check: fxr1

What the agent that checked it reported.

## Found and fixed

- **Where:** crates/sb-fx/src/fxr1/write.rs, Layout::write_all **Problem:** An effect of BB (v2) that C# saves could not be saved. When a root's container node (type 141) was met before its root, it was left for the root to write. If the root can only be reached through that node, or is its own container node, nobody wrote it, and the save failed with "is referred to, but isn't a part of the effect". No data was lost. The games' effects are not expected to have such loops, but an edited or damaged one can. These nodes are now put off and written last, as C# does (deferredV2). **Test:** unusual_effects_are_written_the_same
- **Where:** crates/sb-fx/src/fxr1, writing **Problem:** Values the format doesn't have were written without a word, and the file could not be read again: a version other than 1 and 2, a `node_type` that isn't one of the node's own, and a record whose length doesn't fit its kind. C# writes them too. They are now errors. Reading never makes any of them, so no file that can be read is affected. **Test:** values_the_format_does_not_have_fail
- **Where:** parity/Generators/Fxr1Fixtures.cs **Problem:** The fixtures had roots only at the top of an effect. Not covered: roots in containers and conditions, states shared by several roots, a root whose v2 node isn't a container node or is shared, calls without a container, another kind of node as the root, NaN values. Added 32 small effects (fxr1_unusual, 107 KB), each compared after 12 changes. The fixtures that were there are byte-identical after generating them again. **Test:** unusual_effects_are_written_the_same

## Found and left

- A v2 effect with `big_endian` set is written, as in C#, but neither can read it. Reading never gives such an effect, so only an editor that sets the flag could make one. The maintainers may want an error instead.
- The fixtures of the whole crate are 3.5 MB, more than the 2 MB a crate should have. fxr1 has 1.1 MB of it, most of the rest is from fxr3 and ffxdlse.
- A v2 container's second count is saved as the first one if it is negative, as in C#. Only a damaged file has that.
- Garbage words stay at their offsets, as in C#. After an edit that moves things, they end up in other values' upper halves. DS1R's are all 0xCDCDCDCD, but BB has other values. Whether the game looks at them isn't known, so the maintainers may want to drop them when an effect was edited.
- `ActionParams` and the types in it have no defaults. The C# constructors leave their fields null, which can't be saved, and the C# editor only copies them from other effects. An editor that makes new ones has to fill in every field.
- NaN becomes null in JSON and can't be read back from there. This matters only if the app sends effects through JSON. In files, the bits of a NaN are kept.

## Checked and right

- Read beside the C#: every node, field, modifier, action data and tick type, the containers, states, transitions, records, the header and both tables, reading and writing apart. Field order, types, asserts, the wide-only values and both tables of field data order are the same.
- The differences the author allowed: in 93,720 cases, the 90 files that C# reads but can't write and Rust can't read all had an object at offset 0, where C# has a null. In the other 827,382 cases such files were only counted. The limits on overlapping data never refused a file that C# reads and writes.
- The C# bugs in the author's report are in the C# source as described, and are kept.

## Tests

- A scratch program compared both sides on made-up effects in which anything can refer to anything, each after 13 changes, and on those files with one to three damages, about half with asserts ignored: 921,102 cases from 14,174 effects. 298,286 of the damaged files could be read and written. Before the fix, 1,092 cases of the first 93,720 differed, and none does after it. The final code was run on those 93,720, the rest on the code before the errors for impossible values were added. Rust ran with overflow checks on: nothing panicked, and no case of the 93,720 took more than 4 ms.
- 19 single changes to the Rust on purpose: 16 were caught. Two of the others can't make a difference. The third is whether a node exactly at the header's list offset counts as packed (`>` or `>=`): C# has `>`, and so does Rust, but no fixture shows it.
- `cargo fmt`, `cargo clippy` and `cargo test` for sb-fx pass.

## Not verified

- No real game file was available, so it isn't known if the games' own effects survive a save byte for byte.
- That the read limits never refuse a real effect.
- Effects near 2 GB, and speed on large ones.
- Tested on Linux only.
