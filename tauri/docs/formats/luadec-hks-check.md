# Check: luadec-hks

What the agent that checked it reported.

The port gives the text and errors of the C# in everything that was compared, except for names of local variables that only damaged files can have. Nothing in `src/` was changed, neither in luadec_hks nor in the core or the Lua 5.0 passes. The work went into tests.

## Problems

- **Where:** tests/luadec_hks.rs **Problem:** The first report said that every case of the switch in `GenerateIr` was tested with each kind of operand it treats in another way. That was too much: of 56 small changes to the Rust, 23 passed every test. Among them: DATA after DATA, a negative count in SETLIST, the first constant as a key in GETFIELD, SETFIELD and SELF, SETFIELD on a named local, the condition of TEST turned around, FORPREP and TFORLOOP with named locals or as the first instruction, LOADBOOL with a skip at the end, a jump read without its sign, VARARG with one register too many, up-values taken after a closure, numbers of a size other than 4 or 8, strings of length 0. **Fixed:** true. The test `each_instruction_gives_what_the_csharp_gives` has 3,476 small files: each of 92 instructions with 8 sets of operands in 4 surroundings, each pair of 16 instructions that work together, 8 longer sequences and 4 odd files. All 23 are noticed now.
- **Where:** luadec_core/lua_file.rs, names of local variables **Problem:** The C# leaves out names that start with "(", by the rules of a language and not by the first character. A name that starts with U+00AD, U+200D, U+FEFF or a null and then "(" is left out as well, and "(" followed by U+0301 isn't. Rust looks at the first character. 5 files made by hand for this gave another text or another IR. Names in real files are identifiers, so only damaged files can have this. **Fixed:** false. The check of the core changes the same line on the branch `lua-decompiler` (commit 47e0e02a), which covers the null. The other 4 still differ after merging. The first report didn't mention the difference and does now.
- **Where:** docs/formats/luadec-hks.md **Problem:** Two things of the C# were missing: a local table that is put into itself loses its meaning without a warning (`local M = {} M.__index = M` gives `local f0_local0 = {__index = f0_local0}`), and some small files end the C# process with a stack overflow, where Rust returns "The function is nested too deeply." The first is common in real Lua code. **Fixed:** true, in the report. The text is the C#'s and stays.

## What was compared

With a generator and a mutator of my own, not in the repository. The generator makes functions from instructions, not from Lua code: straight code, conditions, loops, closures, tables, calls with unknown counts, debug information or none. The mutator changes operands, instructions, constants, counts and debug information so that the file can still be read in most cases. "Never ends" means that the C# was stopped after 0.7 to 2.5 seconds and that Rust returns one of its errors for jumps, conditions or blocks in a circle.

| Set | Files | Same text | Same error | Unreadable in both | Printer fails in both | C# never ends | C# process dies | Different |
|---|---|---|---|---|---|---|---|---|
| Generated | 9,800 | 7,597 | 1,888 | 0 | 0 | 314 | 1 | 0 |
| Generated, with IR | 2,500 | 1,910 | 497 | 0 | 0 | 93 | 0 | 0 |
| Generated, larger functions | 500 | 96 | 364 | 0 | 0 | 39 | 0 | 1 |
| Mutated | 20,000 | 9,434 | 9,146 | 684 | 23 | 712 | 1 | 0 |
| Mutated, with IR | 3,000 | 1,431 | 1,354 | 101 | 0 | 114 | 0 | 0 |
| Single cases by hand, with IR | 1,075 | 322 | 740 | 8 | 0 | 0 | 0 | 5 |
| Tables in themselves | 4 | 4 | 0 | 0 | 0 | 0 | 0 | 0 |

- 136,416 IR dumps of the generated and mutated files are equal.
- The 5 single cases are the names of locals above.
- The one larger function is the known mistake of the C# with functions of 97 blocks or more, which depends on what was decompiled before: decompiled on its own, the C# gives the message that Rust gives, and so does the C# with that method corrected.
- To see whether those files only take long, the first 300 files of one generated set and the first 400 of a mutated one were run again with a limit of 10 seconds. All 27 that "never end" there still did not end.
- Cases of `GenerateIr`, counted by instruction and kind of operands (first constant, other constant, register, count of 0 and so on): the 143 script files and random files of the fixtures reach all 58 instructions that the C# knows, 5 others, and 148 kinds. The set of 9,000 generated files reaches the 58 and 151 kinds, the first 10,000 mutated files 61 instructions and 216 kinds. The single cases by hand have all 128 values of the instruction's 7 bits.
- Branches put together (this one and `lua-decompiler` at 965406b5, with this branch's `ssa_transform.rs`): 33 tests pass, 3,300 of the generated files are equal, and 4 of the single cases differ (names of locals). That was with an earlier version of the new test that had 3,456 files.

Read beside the C#: `GenerateIr` case by case, `InitializeFunction`, the list of passes, both passes of Havok Script, the reader, and the branches and passes of the core that it uses. The names of locals were the only difference that the first report didn't have.

## Robustness

A debug build on a thread with 1 MB of stack and 6 GB of address space never panicked and never ran out of either:

- 16,000 files of random bytes, random bytes after a header, random code, and random code of known instructions
- 2,492 cut files
- more than 10,000 files with counts such as 4 billion, 2^31 and 2^30 at every position of three files
- 13 kinds of nesting with 500, 3,000, 9,000 and 30,000 levels. The slowest took 9 seconds: 9,000 `and` within each other, which ends with "The decompiled text is too long."

In an optimized build, 14 kinds of small files that could grow without end took at most 3 seconds. The largest was a file of 160 KB with one closure used 5,000 times: 250 MB of text and 493 MB of memory.

## Changes to the Rust on purpose

56, one at a time, in a copy. The tests of the first agent noticed 30 and the new test the other 23 that can be noticed. The last 3 can't: the C# stores which form of LT or LE an instruction had but never reads it (2 changes), and a range of instructions that grows by a DATA it already has around it (by reading only).

## Not done

- The generated files were only compared as whole files. Single functions (`decompile_function`) weren't compared again, beyond the fixtures.
- The compiler of the first agent was used for the fixtures as it is. I read what the C# expects, but there is nothing here to check whether real files look like that.

## Remaining risks

- There was no real `.hks` file and no Havok compiler. All bytecode here, the first agent's and mine, follows what the C# reads. If the C# reads a field wrongly, so does Rust, and nothing here shows it. The first thing to do with the game files is to decompile every `action/script/*.hks` with both programs.
- In functions with 97 blocks or more the C# can give a wrong text, another error, or a result that depends on what was decompiled before. Rust gives the right one, so comparisons with real files will show differences there.
- Merging this branch with `lua-decompiler` gives a conflict at the start of `ssa_transform::run`. This branch's version is the one to keep.
- Stack use was only measured on Linux x64.

## Tests

Final state: 30 tests pass, 0 fail (luadec_core 5, luadec_hks 8, luadec_hks_limits 9, luadec_passes 3, luadec_passes_limits 5). `cargo clippy -p sb-lua --all-targets -- -D warnings` and `cargo fmt --all --check` are clean. All seven fixture files of luadec_hks came out identical when they were generated again, the first agent's six also after the generator was extended. The folder has 444 KB.
