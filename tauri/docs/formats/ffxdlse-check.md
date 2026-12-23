# Check: ffxdlse

What the agent that checked it reported. "Fixed" means fixed in the copy in `unfinished/`.

## Problems

- **Where:** crates/sb-fx/src/ffxdlse/mod.rs MAX_DEPTH, src/ffxdlse/effect.rs FxEffect::read **Problem:** The report said reading at the nesting limit of 128 took 800 to 1000 KB of stack in a debug build. Measured, it overflowed 1 MB and ended the program: nested wrapper effects needed more than 1400 KB, nested calls more than 1000 KB. 1 MB is what the main thread has on Windows. Release builds needed at most about 400 KB. **Fixed:** true
- **Where:** tests/ffxdlse_damaged.rs deep_nesting_fails **Problem:** The test ran on 2 MB threads, so it couldn't show that overflow. The limit is now 64, plain effects are read in a function of their own, and the test runs on a 1 MB thread. The worst case now takes 500 to 600 KB in a debug build. **Fixed:** true
- **Where:** parity/Generators/FfxDlseFixtures.cs, Types **Problem:** No fixture noticed when Param84 listed the class of its inner param after its own; changing the Rust that way left every test passing. Added ds2_type82_tick and ds2_type84_tick. **Fixed:** true
- **Where:** tests/ffxdlse.rs, ESD reading **Problem:** Two checks could be removed without a test failing: bytes left over after the end, and more than 6 arguments in a file. Added the six_args fixture and a test that makes both changes. The generator asserts that C# refuses them too. **Fixed:** true
- **Where:** tests/ffxdlse.rs ffxdlse_new, wrapper effect in the DS2 format **Problem:** The bytes C# writes for this (a file neither side can read) had no Rust test, as the report said. Added new_wrapper_ds2.bin and a byte comparison. **Fixed:** true
- **Where:** src/esddlse.rs, null items in lists **Problem:** C# reads and writes back an ESD with a null event in a list, but Rust refuses it. This is one of the port's declared differences. Random damaged files did hit it, 5 times in about 87,000 cases. From reading EsdDlseConvert, the C# editor can't open such files either (null events, states and transitions, and a map used twice), so the behaviour is unchanged. It is now stated in the module's doc comment. **Fixed:** false
- **Where:** src/ffxdlse/param.rs Param::file_type **Problem:** The type read from the file is written even if the body has since been replaced with another kind, which makes an unreadable file. C# does the same when its FileType is set to a type that doesn't fit. Behaviour kept; the doc comment now says to clear it. **Fixed:** false

## Remaining risks

- No real game files were available. Every fixture is written by the C# library or put together by the generator.
- An effect nested more than 64 levels deep (calls, conditions, wrappers) is refused, where C# has no limit. I don't expect real effects to come close, but couldn't check.
- JSON can't carry every effect the reader accepts. serde_json stops at 128 levels, which is 31 nested calls or 61 nested conditions, and NaN or infinite floats become null and can't be read back. This matters if the app sends whole effects through JSON. The byte format isn't affected.
- EsdDlseConvert (between the DES ESD and the editor's ESD model) isn't ported, so DES ESDs can be read and written but not edited yet. ESD versions 2.0 and 2.1 aren't supported, as in C#.
- The schema parser is stricter than .NET in rare cases: IDs with spaces around them, game names given as numbers, duplicate enum members, the number -0. None of these made a difference for the current ffx_schema.json.
- FFXDLSE.Is, and so FfxDlse::is, also accepts a Demon's Souls ESD, so callers must try EsdDlse first or go by the extension.
- README.md's crate table still has no sb-fx row, and the fxr1 and fxr3 worktrees have their own Cargo.toml and lib.rs for this crate to merge.
- Only run on Linux x64. Stack use on Windows may differ; the test on a 1 MB thread would show it there.

## Tests

Final state, run by me: cargo fmt --all --check is clean, cargo clippy -p sb-fx --all-targets -- -D warnings is clean, and cargo test -p sb-fx gives 18 passed, 0 failed (15 in tests/ffxdlse.rs, 3 in tests/ffxdlse_damaged.rs). The fixtures were regenerated: 323 files, about 785 KB. The older ones came out identical, except the list of damaged files, which now covers the new fixtures.

Also checked, with temporary tools that aren't in the repository:
- I read every C# class in FFXDLSE and ESDDLSE beside the Rust and found no difference in read or write order, conditions, defaults or class listing, beyond the declared ones.
- About 87,000 random damaged or intact files, with and without asserts, went through both C# and Rust. The only 5 differences were ESDs with null events. After the final code change I repeated 15,000 of them, with 2 of those same differences.
- The fixture generator ran with 25 other seeds (148 files each). Values and written bytes were identical. This was before the change of the nesting limit.
- The whole ffx_schema.json (108 actions, 34 node types, 24 enums, including the generator's added cases) matched C# value by value and in order, as did the action views. The report had this as unverified.
- I made 53 deliberate changes to the Rust. 45 made a test fail at once. Three survived because of the test gaps above, and fail now. One more never finished within the time limit, so I count it as noticed. Three survived because they change nothing a file can show: two are equivalent, and dropping the check for map ID 0 still ends in an error. One was replaced by a repeat run. All were undone.
