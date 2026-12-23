# Check: mapfiles

What the agent that checked it reported. "Fixed" means fixed in the copy in `unfinished/`.

## Problems

- **Where:** crates/sb-mapfiles/src/msld.rs, Area::expand_bounds_to_edges **Problem:** When one end of an edge has 0 and the other -0, the new lower bound could get the other zero than C# writes (Vector3.Min puts -0 below 0, f32::min doesn't promise either). Confirmed: 19 of 2,744 crafted files came out with different bytes. min and max now follow .NET, also for NaN, and all 2,744 match. New fixture: msld/zeros. **Fixed:** true
- **Where:** crates/sb-mapfiles/tests/parity.rs, compare **Problem:** Floats were compared as numbers, so 0 and -0 in the JSON counted as the same. They are now compared by their bits. **Fixed:** true
- **Where:** crates/sb-mapfiles/src/nojumpwall.rs and tests/damaged.rs **Problem:** C# reads a NOJUMPWALL with a negative 64-bit count as an empty list when the count's lower half isn't negative, so a save drops the keys. Rust refuses the file. The previous report covered this only under 64-bit cuts, and the damaged-file test passed only because its seed never made such a file. Rust still refuses. Its message now gives the count in hex, which lets the test recognise the case. **Fixed:** true
- **Where:** parity/Generators/MapFilesFixtures.cs, acb/*_paths **Problem:** No ACB fixture needed the padding before the offset index: removing bw.pad(4) passed every value and byte test, and only the damaged-file hashes noticed. The path was shortened so that the padding is used. **Fixed:** true
- **Where:** parity/Generators/MapFilesFixtures.cs, WALL **Problem:** No fixture had triangles with the tree flag off, or a cell with a child count but no children offset. Added wall/triangles_no_tree. **Fixed:** true
- **Where:** parity/Generators/MapFilesFixtures.cs, HKXPWV, CLM2 and IVINFO **Problem:** Three branches had no fixture: HKXPWV with UnkC 2, a CLM2 mesh with a negative entry count (reads as none), and an IVINFO of the wrong length. Added hkxpwv/unk_c_2, clm2/negative_count and ivinfo/longer. **Fixed:** true
- **Where:** crates/sb-mapfiles/tests/parity.rs, writing **Problem:** The tests only wrote what they had read, so values that are cut or dropped on writing were never tested. Removing the 15-bit mask of BREAKGEOM's unk00 passed all tests. The new test values_that_are_not_saved builds such objects and compares them with files C# wrote (fixtures unsaved/*.dat): BREAKGEOM, BTPB, FVB version 1, MPW, WALL, and HKXPWV for all four games. **Fixed:** true
- **Where:** crates/sb-mapfiles/tests/damaged.rs **Problem:** The result of T::is on damaged files was thrown away, so a wrong length check in is() went unnoticed. The generator now notes C#'s Is with every outcome, and the test compares it. **Fixed:** true
- **Where:** crates/sb-mapfiles/tests/parity.rs, Deserialize **Problem:** Nothing tested reading the types back from JSON, although all derive Deserialize. Every fixture now also goes to JSON and back and must be unchanged. No fault was found. **Fixed:** true

## Remaining risks

- No real game files were available. All fixtures have made-up values written by the C# library, so whether the games' own files survive a save byte for byte is as unknown as it is for C#.
- Rust refuses some damaged files that C# reads, because C# cuts 64-bit offsets and counts to 32 bits. This was seen in BTPB, BREAKGEOM, WALL and NOJUMPWALL, and it is deliberate.
- The limit on data reached by offset (16 times the file's size plus 64 KB), the 1,048,576 objects of BREAKOBJ and the 100 levels of WALL cells were chosen, not measured on real files. The writer doesn't check the last two, so a file built through the API past them can be written but not read again.
- BREAKOBJ can take 32 MB or more for a 131 KB file of objects without data, since each is one bit in the file. Its object limit caps this.
- Kept C# bugs: a big-endian HKXPWV (PS3) saved unchanged can't be read again, an ACB in big-endian with its offset index at a multiple of 0x10000 can't be read, and AITH drops bytes after its last whole entry. The maintainers should decide on the HKXPWV one before Rust saves such files.
- NaN floats are compared as written bytes only, in crafted MSLD files and randomly damaged files, not in the JSON values. A NaN turns into null in JSON and can't be read back, which matters if the app sends these types through JSON.
- i64 and u64 values (WALL IDs, break pieces) go to JSON as plain numbers. JavaScript would round those above 2^53, so the app needs another form if it ever sends them back.
- WALL files whose cells contain themselves count as unreadable without running C#, which would crash on them.
- The larger comparison with C# used scratch tools under tmp-mapfiles (oracle and fuzz) that aren't part of the repository. The crate's own tests repeat a smaller version of it.
- The README's table of crates still has no row for sb-mapfiles. It was left alone because other agents may be editing it.
- Tested on Linux only.

## Tests

Final state in tauri: cargo fmt --all --check is clean, cargo clippy -p sb-mapfiles --all-targets -- -D warnings is clean, and cargo test -p sb-mapfiles passes 27 tests with 0 failures (22 in parity.rs, 5 in damaged.rs). A second run of the generator gave the same 223 fixture files; the whole crate is about 550 KB.

Reading: I read each ported C# class beside its Rust counterpart, along with the C# reader, writer and SoulsFile base class. The MSLD zeros were the only output difference I found.

Comparison with C#: I built a scratch program around the C# library and gave both sides the same files, compiling Rust with overflow checks on.
- 296,513 changed or cut fixtures, about half with asserts ignored, comparing Is and a hash of the rewritten file. This includes MFR cells after UpdateCells and MSLD bounds after expanding. All match except 1,348 files with 64-bit offsets or counts outside the 32-bit range, which C# cuts and Rust refuses. Where both failed to read or write, that counted as a match whatever the error said.
- 21,344 built files: MSLD bounds from 14 special floats (zeros, NaN, infinities), 60,000 random MFR boxes at ten depths and eight grid sizes, and names with unpaired surrogates and byte order marks in FVB, ACB and BTPB. All match after the fix.
Nothing panicked or hung.

Changing the Rust on purpose: I ran 35 different single changes to it. Before my additions, 6 passed every test and others were caught only by the damaged-file hashes. I retried four of the six (BREAKGEOM's mask, CLM2's negative count, and the length checks of MPW and IVINFO) and all are now caught, as are the ACB padding and WALL cases. Not retried: the length check before HKXPWV's DeS header and MSLD's negative edge count; from reading the code, a file that differs there fails anyway in nearly every case. Two further MFR changes also passed: one has no effect, and the other (negative half extents) is only covered by the scratch comparison. All changes were undone.

Claims in the report: CCM, FMB, NVVE, ONAV, PMDCL, PRIB and RMB have no use in the C# source besides names in comments and strings, as reported. The previous test count (26) was right. Its statement that all damaged files match except for cut 64-bit values holds, but the test could have failed with another seed (see the NOJUMPWALL item).

Files changed: src/msld.rs, src/nojumpwall.rs, tests/parity.rs, tests/damaged.rs and tests/fixtures in the crate, and parity/Generators/MapFilesFixtures.cs. No other crate was changed; Cargo.lock has only the new crate's entry from before. Nothing was committed.
