# Check: lua50-compiler

What the agent that checked it reported. "Fixed" means fixed on the branch `lua-compiler`.

## Problems

- **Where:** src/lua50_compiler/parser.rs `whilestat`, code.rs `concat` **Problem:** The report said that thousands of jumps to one place are compiled quickly. They weren't if there were `while` loops between them (each loop forgot where the lists of jumps end), or if a list grows at its start (`elseif false and b == c then if false then end`). 30,000 such pieces took 5 to 10 seconds in a release build, and four times as long for twice as many. The bytecode was right. The end of each list is now kept beside the code; the same sources take at most 0.2 seconds. Three such sources are in the test `many_jumps_to_one_place`, and three shorter ones in the fixtures. **Fixed:** true
- **Where:** fixtures, `LoadNil` **Problem:** No fixture set a local variable to nil right after an instruction that did the same for registers it doesn't join, or that already covers it. Two mistakes there went unnoticed. Added seven sources. **Fixed:** true
- **Where:** fixtures, priority of operators **Problem:** No fixture had `-a * b` or `-a / b`, so a wrong priority of the unary operators went unnoticed, as did one of `or` that only shows in rows of 200. Added every pair of two operators, the unary ones with each, and long rows of six of them. **Fixed:** true
- **Where:** fixtures, line numbers **Problem:** No fixture had a function without a name, or a local one, whose `(` is on another line than the word before it. That line is stored in the bytecode. Added four sources. **Fixed:** true
- **Where:** fixtures, numerals **Problem:** No numeral had the length of those that the DLL rounds up without being halfway, so dropping the check for halfway went unnoticed. Added two. **Fixed:** true
- **Where:** tests/lua50_compiler.rs `errors_show_as_text` **Problem:** `CompileError`'s text was only tested with first bytes below 0xF0. Added the results of .NET for the rows from 0xF0 and for the double codes. **Fixed:** true
- **Where:** src/lua50_compiler/mod.rs `refuse_precompiled` **Problem:** Lua calls the chunk "binary string" in these messages if its name starts with an escape character. The port gave the name. The application can't get there. Added, with fixtures for four names. **Fixed:** true
- **Where:** docs/formats/lua50-compiler.md **Problem:** It said that tens of thousands of `elseif` take the DLL minutes. Measured: 5 seconds for 40,000, 30 seconds for 100,000. Corrected, with the new numbers of cases. **Fixed:** true

The bytecode and messages of the port itself were right in every case I compared.

## Read beside the C

I read llex.c, lparser.c, lcode.c, lopcodes.h and ldump.c function by function beside the Rust, with the parts of lobject.c, lmem.c, lundump.c, `Lua50Compiler`, `Lua50` and `LuaCompile` that matter. These are all the differences in behaviour I found:

- Bytecode as source is refused ("already compiled: ..."), where Lua loads it and writes it again. `LuaBank` saves only what `LuaParser` accepts, so the application doesn't get there.
- Assignments with thousands of variables give "function or expression too complex", where the DLL runs out of stack and ends the program.
- Long lists of jumps don't take longer and longer.
- "not enough memory" can't come: Rust ends the program if there is no memory. Memory stays in proportion to the source (below).

Differences only in structure, which I found to give the same: the loop and the set of registers in `assignment`, `finish_func` for the end of the main function, the buffer that is emptied instead of ended with a zero, `None` instead of a token for no token ahead.

## Remaining risks

- The DLL and the Rust only ran on Linux x64, the DLL under Wine. Nothing ran on Windows. The command for Windows in the report is still untried.
- No game scripts were available.
- "too many lines in a chunk" and "code size overflow" are only read, not run: they need sources of about 2 GB.
- A script with dozens of functions inside each other, each full of local variables, compiles up to 4 times slower than with the DLL, because names are compared as text: 26 seconds for 2.4 MB with 66 functions of 190 variables (DLL: 6). The time grows with the source, not faster, and ordinary scripts take milliseconds, so I left it.
- Stack: I found no source that needs more than 400 KB in a debug build or 128 KB in a release build, which agrees with the report. Windows may differ; the tests on 1 MB threads would show it there.
- The callers' part isn't in this piece: `LuaCompile.EscapeTrailBytes` must run before `compile`, or characters like 表 and ソ in quoted strings lose their second byte, as in Lua.

## Tests

Final state, run by me in `tauri/`: `cargo fmt --all --check` is clean, `cargo clippy -p sb-lua --all-targets --locked -- -D warnings` is clean, and `cargo test -p sb-lua --locked` gives 8 passed, 0 failed (4 in `tests/lua50_compiler.rs`, 4 in `tests/lua50_compiler_damaged.rs`).

The fixtures have 1,732 cases now (1,704 before): 1,031 with bytecode, 701 with a message, 347,843 bytes. The generator of the first agent gave its committed files again, byte for byte, and mine gave the same files twice. Bytecode longer than 280 bytes is now stored as length and hash (before: 360), to stay under 350 KB.

Compared with the DLL under Wine, with a generator of my own that shares nothing with the first one. Every byte of bytecode and message was the same:

| Sources | Number | Of them compile |
|---|---|---|
| Random programs, some near 200 variables, 250 registers and 262 constants | 403,000 | 307,680 |
| Programs of local variables, nil, short conditions and multiple assignments | 280,000 | 182,610 |
| Programs with tokens removed, added or exchanged | 263,000 | 10,192 |
| Programs with changed bytes, and random bytes | 233,000 | 15,965 |
| 59 constructs inside each other, one kind or mixed, mostly around the limit of 200 | 243,000 | 110,370 |
| Lists of numerals | 393,000 | 250,169 |
| Tokens in any order | 203,000 | 767 |
| Sources one below, at and above the last size that compiles, for 36 kinds of limit (jumps, conditions, registers, variables, parameters, upvalues, levels) | 10,200 | 5,030 |
| Jumps around the longest possible, 131,071 instructions | 1,010 | 244 |
| Around 262,143 constants, items and functions, long names and strings | 1,010 | 769 |
| Six files cut at every byte | 5,905 | 1,008 |
| **All** | **2,036,125** | **884,804** |

1,021,205 of these ran after the change of the jump lists, and 66,105 with the very last code. Lua's own `test/*.lua` and `etc/*.lua` (22 files) also gave the same.

- 3 million numerals were in the lists that compile, in nine of the twelve runs. 77,500 of them are ones that the DLL doesn't round correctly (long ones, exponents beyond 5200, some halfway ones), and the port gives the DLL's number.
- `CompileError`'s text was the same as .NET's for all 256 single bytes, all 65,536 pairs and 200,000 random strings.
- With a build of the C source that counts branches, my sources reach every branch of llex.c, lparser.c and lcode.c except those that can't be reached or need 2 GB. The first fixtures missed only the ones for `LoadNil` above, but the mistakes show that reaching a branch isn't testing it.
- Time and memory: 40 kinds of source of 8 MB (names, strings, comments, numerals, open brackets, statements, chains) take at most 0.8 seconds in a release build, except the one under Remaining risks. Of 5,200 random pieces that were each repeated 3,000 or 30,000 times, the slowest took 0.2 seconds. Memory was at most 50 bytes per byte of source.
- 28,000 random programs, most of them deeply nested, ran in a debug build on a thread with 1 MB of stack.
- I made 124 deliberate mistakes in a copy of the Rust, one at a time. 103 made a test fail at once. Nine showed the gaps above and fail now. Twelve still go unnoticed: by my reading, eleven change nothing in the output, and one (the highest line number) needs 2 GB.
