# Check: gfx-facegen

What the agent that checked it reported.

## Found and fixed

- **Where:** crates/sb-gfx/src/zlib.rs, compress **Problem:** Compressed movies (CFX, CWS) of more than about 200 KB came out with other bytes than C# writes. The content was the same. 10 of 60 large movies differed. .NET compresses into a buffer of 8 KB, and zlib's output depends on that; the Rust gave it more room. It now uses 8 KB as well, and all of a second set of 60 match. New fixture: large.cfx.
- **Where:** crates/sb-gfx/src/records.rs, Filter::write **Problem:** A filter whose data has the wrong length for its type was written, and the tag could not be read as a placement again. C# does the same. Rust now returns an error.
- **Where:** crates/sb-gfx/src/swf.rs, SwfWriter::string **Problem:** A name, label or text with a null in it was written, and the rest of it was then taken for other fields. C# does the same. Rust now returns an error.
- **Where:** crates/sb-facegen/src/tri.rs, write_to **Problem:** A TRI with UV faces but no UVs was written with a UV count of 0, which means something else, and could not be read again. C# does the same. Rust now returns an error. No file that was read can be in this state.
- **Where:** crates/sb-facegen/src/util.rs, product **Problem:** C# reads an EGT whose width times height exceeds 32 bits, because the product wraps. Rust refuses it, as reported, but the damaged-file test would have failed on such a file: its seed never made one. The message now has the product, by which the test recognises the case.
- **Where:** both tests/parity.rs, compare **Problem:** 0 and -0 in the JSON counted as the same. Floats are now compared by their bits. No fault was behind it.
- **Where:** tests of both crates **Problem:** Changing the Rust on purpose showed what no test noticed: the smallest size `is` accepts, matrix terms that are not stored, modes with a weight of 0, and 64-bit counts cut to 32 bits. Each has a test now, the first with fixtures from C# (matches.json).

## Found and left

- **The same compression fault is likely in sb-containers** (crates/sb-containers/src/deflate.rs, deflate), which is merged and has the same loop. Files over about 200 KB in DCX with deflate would get other bytes than from C#, with the same content. Not tested there, and outside this piece. The fix is the one in zlib.rs.
- Rust refuses some damaged files that C# reads: F2TR with 64-bit offsets or counts beyond 32 bits, and EGT whose size wraps. C# would save such an F2TR with other data.
- A big-endian file with a first count of 0, and an EGM with more than 10,000,000 vertices, are read in the wrong byte order. As in C#; real files have neither.
- C# drops what version 1 of F2TR and PlaceObject2 have no place for, without a message. Rust does the same.
- A compressed movie may take up to 2 GB when opened, as in .NET. Deflate can't exceed about 1000 times the file's size.
- NaN and infinite floats turn into null in JSON and can't be read back, which matters if the app sends these types through JSON.

## Checked and right

- Each C# class was read beside its Rust counterpart, reading and writing separately. No difference in order, types, padding, asserts or defaults.
- The report's C# bugs and deliberate differences hold against the source. Run in C#: sprites nested 20,000 deep do crash it with a stack overflow, 60 deep do not. A placement name with a null, a filter of the wrong length and a TRI without its UVs do give files C# can't read back properly.
- Scratch comparison with C#, Rust built with overflow checks: about 338,000 changed, cut, shortened and lengthened fixtures in two runs, half of them with asserts ignored. Compared were `Is`, whether reading and writing work, a hash of what is written, and the number of tags kept raw. After the fixes the only differences are the refusals above. Nothing panicked or took over 1.5 seconds.
- 34 single changes to the Rust. 10 passed all tests at first. Two of these have no effect. The other 8 have a test now, and 7 of them were tried again and are caught (not the size check of EGT). Undoing the compression fix is caught too.
- Regenerating leaves all the earlier fixtures byte-identical.

## Not verified

- No real game file was available. Whether real .gfx, .ctl, .egm, .egt, .tri and .flver2tri files survive a save byte for byte is unknown.
- The limits (sprites 64 deep, F2TR data of 4 times the file's size) were chosen, not measured on real files.
- The comparison program is not in the repository. The crates' tests repeat a smaller version of it.
- Tested on x64 Linux only.
