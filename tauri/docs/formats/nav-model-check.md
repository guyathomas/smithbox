# Check: nav-model

What the agent that checked it reported. Everything marked as fixed is in the crate.

## Problems

On maps with valid lists and indices the crate gave the same results as the C#. The faults were in rare cases, in the report, and
above all in the tests.

- **Where:** gates.rs, add_pair **Problem:** A gate from a navmesh to itself panicked or got a wrong partner. The user interface doesn't offer such gates. **Fixed:** true
- **Where:** gates.rs, set_cost **Problem:** On a navmesh with more than 16 gates in a game with 16 costs, only one of the two costs was set. The C# throws. It does nothing now. **Fixed:** true
- **Where:** mesh.rs **Problem:** A face with a negative number of edges counted as empty where the C# throws, and one whose first edge is close to 2^31 was an error where the C# finds no edges. **Fixed:** true
- **Where:** edit.rs, empty_copy and translated_copy **Problem:** They changed the cost graph of every game's files. The C# does so only for Bloodborne, DS3 and Sekiro. (Found by the agent that ported nav-rules.) **Fixed:** true
- **Where:** map.rs, replace_files **Problem:** A file that was removed and came back, as undo does, lost its binder ID. **Fixed:** true
- **Where:** mod.rs, min and max **Problem:** They gave the other zero than .NET for +0 and -0. No result depended on it. **Fixed:** true
- **Where:** nav-model.md **Problem:** `NvcFile.Opposite` was called unused, but five places call it. It is ported now, as `NvcFile::opposite`. `NavSetups.Centres` and `NavHavok` weren't mentioned. **Fixed:** true
- **Where:** tests **Problem:** Of 128 deliberate mistakes, 54 passed all tests, and at least 31 of those change results. The maps had no navmesh with more than 16 gates, no empty connectors, no wrong indices, model IDs or order of entries, and no positions that aren't numbers. The new steps after "Spoil" have all of these, and the root box of a face tree is compared with its w. **Fixed:** the steps were added, but the mistakes weren't tried again

## Found and left

- When the gate lists of a damaged NVA overlap, an edit of one shows in the other in C#, since both hold the same objects. Here
  they are copies.

## Checked and right

- Every C# function was read beside its Rust counterpart, in both directions: profiles, NameIDs, binder IDs, the 75 issue
  codes, generator parameters, paths, sets, quarters, placement, remapping, gates, model edits, setups, trees, overlay, picking.
- Regenerating gives the same bytes, and the parity project builds as a whole.
- No failed or refused edit changed a map.

## Remaining risks

These mistakes would pass the tests and were not shown to be harmless: a wrong separator in `packed_map_id`; `empty_copy` keeping
clearance seeding or streaming sets; `unk44` and `unk54` of new entries; NameIDs of Nightreign's m19 maps; the binder ID of a file
after an edit; a stride of face data other than 1; files with two navmeshes or a mediator of another mesh; several arrays of user
edge setups in one file; setups in Sekiro that go one way.

No file of a real game was read.

## Tests

Comparison with C#: scratch programs (not in the repository) did the same random edits on both sides, with overflow checks on in
Rust, and compared every result, the bytes of all files, and undo and redo.

- 176 sound maps with 9,749 steps: equal, but for the cost above
- 240 maps with damaged lists, NaN and far away vertices, about 13,800 steps: all equal
- 240 maps with wrong indices inside meshes: equal, but for the faces above, and no panic
