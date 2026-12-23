# Check: nav

What the agent that checked it reported. Everything marked as fixed is in the crate.

## Problems

No difference was found in what the crate reads or writes for a file that both sides accept. The faults were in what an
editor can build, and in the tests.

- **Where:** crates/sb-nav/src/ngp.rs, Mesh **Problem:** A mesh with more or fewer face flags than faces was written as in C#. The file has one count for both, so it is read back with wrong data and no message. Writing now fails. No file that was read can have this. **Fixed:** true
- **Where:** crates/sb-nav/src/nvm.rs, Triangle **Problem:** An obstacle count above 0x3FFF, or a negative one, changed the triangle's flags on saving, as in C#. Writing now fails, and the limit is public as `nvm::MAX_OBSTACLES`. No file that was read can have this. **Fixed:** true
- **Where:** crates/sb-nav/src/nva.rs, Section **Problem:** `Section::default()` had version 1. For navmeshes that made a file that can't be opened again. C# has no such constructor for navmeshes. The default is gone; use `Section::new(version)`. **Fixed:** true
- **Where:** crates/sb-nav/tests/damaged.rs, is_only_noticed_here **Problem:** Two exceptions were too wide. Any "Negative count" error in an NVC was allowed, and so was any error in any format that named a number above 2^31. Now an NVC must really have a negative section or entry count, and the number must be the offset of a failed read in a version with 64-bit offsets. No mismatch had been hidden. **Fixed:** true
- **Where:** crates/sb-nav/tests/parity.rs, compare **Problem:** 0 and -0 counted as the same. Floats are now compared by their bits. **Fixed:** true
- **Where:** crates/sb-nav/tests/parity.rs **Problem:** The tests only wrote what they had read. Nothing tested edits, or saving a file as another version. The new fixture changed.txt has C#'s result for 128 edits of 14 files: five NVA files saved as each of the seven versions, changed byte orders, and entries added and removed. A navmesh added at the end without gate nodes was one such gap: giving it a wrong index passed all tests before. **Fixed:** true
- **Where:** crates/sb-nav/tests/parity.rs **Problem:** Nothing compared `is` for short files, or read the types back from JSON. Both are tested now (fixture matches.txt). No fault was found. **Fixed:** true
- **Where:** docs/formats/nav.md, "Deliberate differences" **Problem:** It says that a navmesh section of version 19, read with "Ignore asserts", gets the ER layout. The code gives it Sekiro's layout, as C# does, and a fixture covers that. There is no difference here. **Fixed:** corrected by this report

## Found and left

- NVA and NVC section versions, and `Nvc::version`, can be set to values that can't be read again. With "Ignore asserts" such files can be opened, and C# saves them, so the writer can't refuse them.
- Saving an NVA as another version drops what that version has no place for: Unk14 and Unk18 of gate nodes, the gate nodes themselves in the old BB version, point lists, and sections 11 to 13 in the Duskbloods version. C# does the same without a message. An editor that offers this should warn.
- An NVA with connections but without section 5 or 6 can't be opened here. C# opens it but can't save it, unless its connectors are removed first.
- A NaN becomes null in JSON and can't be read back. `GateNode::unk18` is an i64, which JavaScript rounds above 2^53. This matters only if the app sends these types through JSON.

## Checked and right

- Every C# class was read beside its Rust counterpart, reading and writing separately: order, types, signedness, version branches, padding, asserts, defaults, and the offsets of empty lists.
- The C# bugs listed in nav.md are real, apart from what this report says about them.
- Regenerating left all existing fixtures byte-identical. nav.md counts 254 fixture files; there were 294, and there are 296 now.

## Remaining risks

- No real game file was tested, so nobody knows yet whether the games' own files survive a save.
- The limit on lists (4 times the file and 64 KiB) and the 100 levels of trees are guesses. A file past them can't be opened, though C# may open it. Such files were left out of the comparison below.
- Tested on Linux x64 only.

## Tests

In tauri: cargo fmt --all --check and cargo clippy -p sb-nav --all-targets --locked -- -D warnings are clean, and cargo test -p sb-nav --locked passes 19 tests (12 parity, 7 damaged). The fixtures are 296 files of 874 KB together.

Comparison with C#: a scratch program (not in the repository) gave both sides the same files, with Rust's overflow checks on. It ran 627,300 changed or cut fixtures, about half with asserts ignored and a third with an edit before saving. It compared `is` and a hash of what was written. About 268,000 files were written by Rust. About 50,000 were skipped: those with 64-bit offsets beyond 2 GiB, and those past the limits above, some of which end the C# program. All others match, except for:

- big-endian Scholar files, which C# can't read
- negative section counts, and negative entry counts in an NVC, which C# takes for none
- connections that don't exist because section 5 or 6 is missing
- face flags and obstacle counts that are refused since this check

Where both failed, that counted as a match whatever the error said. Nothing panicked or hung.

Changing the Rust on purpose: of 34 single changes, 31 were caught. Two of the others have no effect on the result. The third was the added navmesh above, and is caught now. All changes were undone. 11 were caught only by the hashes of damaged files.
