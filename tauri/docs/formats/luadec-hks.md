# Port: luadec-hks

What the agent that wrote it reported.

**No Havok Script file of a game and no compiler for it were available.** The bytecode of all tests comes from a compiler and tools written for this, from what the C# reads. So the port is shown to do what the C# does. Whether real files look like the test files isn't shown (see "Only as right as our reading of the C#").

## Crate

sb-lua (`src/luadec_hks`)

## Ported

- luadec_hks::HksDecompiler (LanguageDecompilers/HksDecompiler.cs): bytecode to IR for every instruction the C# knows, the count of parameters, the list of passes in the same order with the same names.
- luadec_hks::cleanup_havok_instructions and merge_multiple_bool_assignment (the two passes only Havok Script uses).
- luadec_hks::decompile (the decompiling in Editors/Havok Editor/Data/HavokScriptIndex.cs, `HavokScript.Load`): the whole file through its main function, `\n` line ends, no check of the version.
- What only Havok Script reaches in the core and the passes (the reader for files, debug information, assignments after a taken jump, SELF ranges, DATA instructions, the third expression propagation) was there already, written with the core. It ran for the first time here, and only the count of parameters needed changes.

Who uses this in the application:

- `HavokScript.Load` is the only user of HksDecompiler. It decompiles the main function, which has all others within it, so the whole file at once. (The design notes say one function at a time. That isn't so.)
- LuaFile is used there, in `LuaDecompile.cs` (Lua 5.0, ported with luadec) and in `Smithbox.Tests/LuaCompileTests.cs` (constants of Lua 5.0 files).

## Not ported

- **Item:** The disassembler in HksDecompiler (`Disassemble`) and its table of operand modes **Reason:** Nothing in Smithbox calls it.
- **Item:** HavokScriptAnnotations, the index of functions and strings, source text in Shift-JIS and DCX in HavokScriptIndex.cs **Reason:** Not part of the decompiler.
- **Item:** `LuaDecompile.IsBytecode` **Reason:** It is ported with the language tools (lua_lang). `HavokScript.Load` asks it before it decompiles, and so should the caller here.
- **Item:** The stack trace that C# adds to the message of a failed pass **Reason:** It holds C# method names. The part before it is the same.

## C# bugs

Seen in the text of the test files. The Rust output is the same.

Code that is wrong without a warning (`is_incomplete` says false):

- **Where:** TAILCALL_I whose last argument is a call or `...` (B = 0) **Problem:** All arguments are dropped: `return g(h())` becomes `local f1_local1 = h() return g()`. **Handled by:** Same text kept, fixture `returns`.
- **Where:** SETLIST up to the last value of a call or `...` (B = 0) **Problem:** The first value takes the place of the table: `{f()}` becomes `f()`, and `{1, 2, f()}` becomes `1`. Only `{...}` is right. From the 51st value on the instruction is ignored. **Handled by:** Same text kept, fixture `tables`.
- **Where:** SETFIELD, SETTABLE, SETTABLE_S, SETTABLE_S_BK with the function's first constant as the value **Problem:** Constant 0 is taken for register 0: `local a = 1 a = g() t.b = 1` becomes `t.b = a`. The other instructions handle this case. **Handled by:** Same text kept, with a comment in the code.
- **Where:** CLOSURE, up-values that are up-values of the enclosing function as well **Problem:** They are taken for registers of the enclosing function: in `deep` the function within a function assigns a parameter to itself. If that register has no value the whole file fails with "The given key 'REG1' was not present in the dictionary." A comment in the C# says that this case wasn't known. **Handled by:** Same, fixture `deep`.
- **Where:** VARARG **Problem:** It assigns B registers, but if it is as in Lua 5.1, B is one more than the count. `local a, b = ...` gets a third local. **Handled by:** Same text kept.
- **Where:** Values made with `and`/`or` **Problem:** `a = b and 1 or 2` becomes an `if` whose branches leave out the code after it in one of the cases. **Handled by:** Same text kept, fixture `values`.
- **Where:** A local table that is put into itself (`local M = {} M.__index = M`) **Problem:** The element goes into the constructor, where the table has no value yet: `local f0_local0 = {__index = f0_local0}`, or `M = {__index = REG0}` with a name that doesn't exist. With more of them the C# can end the process with a stack overflow. **Handled by:** Same text kept. Instead of the overflow Rust returns "The function is nested too deeply." (Found by the check.)
- **Where:** Strings **Problem:** Printed without escapes, and any string key as `.key` (as for Lua 5.0). They are read as UTF-8, so Shift-JIS strings would become U+FFFD. **Handled by:** Same text kept, fixture `strings`.

Files that fail as a whole:

- **Where:** Calls and returns with `...` as the last value (`g(a, ...)`, `return ...`) **Problem:** resolve-ambiguous-call-args only looks for a call: "Ambiguous argument function call without preceding ambiguous return function call". **Handled by:** Same error, fixtures `varargs` and `varargs2`.
- **Where:** Instructions the C# has no code for **Problem:** "Unimplemented opcode …" for CALL_C, CALL_M, TAILCALL, TAILCALL_C, TAILCALL_M, EQ_BK, GETTABLE_N, SETTABLE_N, SETTABLE_N_BK, SETTABLE_BK, TESTSET, CLOSE, NOT_R1, NEWSTRUCT, GETFIELD_MM, and all INTRINSIC, SLOT and CHECKTYPE instructions. One of them in one function is enough. **Handled by:** Same error.
- **Where:** `repeat` loops **Problem:** Most fail in build-ast with "Index was out of range" (as for Lua 5.0). **Handled by:** Same error, fixture `repeats`.
- **Where:** Loops of more than 32,767 instructions **Problem:** The jump back is decoded wrong: "Control flow is corrupted", or a label that isn't found. **Handled by:** Same error.
- **Where:** cleanup-havok-instructions **Problem:** Index error if the last instruction of a function is a DATA. No compiler does that. **Handled by:** Same error.
- **Where:** merge-multiple-bool-assignment **Problem:** With debug information for the LOADBOOL but not for the LOADNIL after it: "Value cannot be null. (Parameter 'collection')". **Handled by:** Same error.
- **Where:** A damaged count of parameters **Problem:** The C# reserves memory for each of up to 2 billion parameters before it notices that there are only 256 registers. **Handled by:** Rust notices it first, see below.

Smaller ones:

- merge-multiple-bool-assignment doesn't look at the last two instructions of a function.
- The names of a loop's variables are looked up two instructions after FORPREP and one after TFORLOOP. Lua 5.1 has them one after FORPREP and at the start of the body. SELF, GETUPVAL and FORLOOP never look for a name.
- Some loops end as warnings without the function's text, as for Lua 5.0: in the fixtures `loops` and `nested` a `return` or `break` within the body, and a `while` in a `for … in` in a `for`.

## Deliberate differences

- Everything in `luadec.md`, "Deliberate differences", applies here: right dominance frontiers in functions with 97 blocks or more, errors where the C# never ends, limits on depth and size, a thread with its own stack.
- A count of more than 256 parameters gives "Register number out of bounds" without reserving memory. The C# gives the same message if it gets the memory (tried with 150 million), and "Exception of type 'System.OutOfMemoryException' was thrown." if it doesn't.
- `decompile_function` tells the decompiler how many up-values the function has. In the C# the caller of `DecompileLuaFunction` has to set `UpValueCount`, or a function that assigns an up-value fails with "Reference to unbound upvalue". Smithbox only starts with the main function, which has none.
- The C# leaves out names of local variables that start with "(" by the rules of a language, not by the first character. So a name that starts with a soft hyphen, U+200D or U+FEFF and then "(" isn't a name there, and "(" with an accent (U+0301) is one. Rust looks at the first character only. No identifier has any of these. The check of the core changes this for control characters before the "(", on its own branch.
- The C# ends up in code for Lua 5.3 for a file with version 0x53, which always fails. `LuaFile::read` returns an Unsupported error for it.

## Api

```rust
use sb_lua::{luadec_core::LuaFile, luadec_hks};

let file = LuaFile::read(&data)?;                       // after DCX, for data that starts with ESC "Lua"

// HavokScript.Load: all of the file. InvalidOperation with the C#'s message if a pass fails.
luadec_hks::decompile(&file) -> sb_io::Result<String>
luadec_hks::is_incomplete(text: &str) -> bool           // the same as for Lua 5.0

// One function with those within it, by its index in file.functions() (0 is the main function). Its text starts with
// "function (…)", without a name, and up-values of functions around it are UPVAL0 and so on.
luadec_hks::decompile_function(&file, function_id: usize) -> sb_io::Result<String>

// For the IR after each pass, with luadec_core::decompile_lua_function or decompile_single_function
luadec_hks::HksDecompiler
```

- `decompile` doesn't look at the version, because `HavokScript.Load` doesn't: a Lua 5.0 file mostly gives an error. Ask `file.version()` for `LuaVersion::Lua51Hks` if that matters.
- If one function fails, `decompile` fails for the whole file. `decompile_function` can still get those that don't have the failing one within them. The C# application has no such fallback.
- The names in `file.functions()` are only there with debug information.

## Changed existing

Each in a commit of its own, because the core is checked on another branch at the same time:

- luadec_core, "Let the decompiler's core decompile one function of a file": `decompile_single_function`, `LuaFile::functions_within`, and `Function::constant_text` (the text of a constant that isn't a string, for instructions that take a field's name).
- luadec_passes/ssa_transform.rs, "Don't reserve memory for the parameters a damaged Havok Script file counts".
- luadec_passes/{ssa_transform,eliminate_dead_assignments,detect_local_variables}.rs and luadec_core/exception.rs, "Fail as the C# does if a Havok Script file counts a negative number of parameters". Lua 5.0 has one byte for that count, so nothing changes for it.
- src/lib.rs: the module.

The check of the core (branch `lua-decompiler`, commit 965406b5) also changes the start of `ssa_transform::run`, for the same damaged counts, so merging the two gives a conflict there and nowhere else. The version of this branch is the one to keep: a negative count gives the C#'s message about the capacity, and more than 256 fail with "Register number out of bounds" in both. Tried by the check of this piece with that commit: all 33 tests of both branches pass, and 3,300 generated files give the C#'s results, 2,500 of them with the IR.

## New dependencies

None.

## Tests

17 tests in tests/luadec_hks.rs (8) and tests/luadec_hks_limits.rs (9). The fixtures (444 KB) are written by parity-app/Generators/ScriptLuadecHks.cs. It has a compiler from a subset of Lua 5.1 to Havok Script, built like Lua's own compiler (the same registers, jumps and order), with options for what isn't known: debug information, the size of numbers, DATA after more instructions, the _R1 forms, GETGLOBAL_MEM, the count of parameters, and others.

- Scripts: 25 written for this, most of them compiled in 3 ways, 83 files. 69 texts and 14 error messages are the C#'s, and so is the IR after every pass (2499 dumps, compared by hash, one script in full).
- Functions on their own: 64, of 27 of the files.
- Random instructions: 60 files with 4 functions each, text or error message and IR.
- Every case of the switch in `GenerateIr` is in those files (a test checks this, with the main kinds of operands), and 5 of the instructions that the C# doesn't know.
- Each of the 92 instructions with 8 sets of operands, with registers that are set before or not, with and without local variables, each pair of 16 instructions that work together, and a few longer sequences: 3,476 small files, text or error message and IR as one hash each. Added by the check, because many small changes to the translation went unnoticed without them. The test makes the same files as the generator, so the fixture only has the hashes.
- Damaged files: 2000, same text, same error message, or an error in reading or printing like in the C#. For two of them the C# would take gigabytes, so only that Rust returns an error is checked.
- Lua 5.0: the 107 programs of the Lua 5.0 decompiler through this one, since the application doesn't look at the version. Same result.
- Limits: nested functions, expressions and conditions, small files of very large instructions, up to 4 billion parameters, wrong counts everywhere, jumps in a circle, 200,000 DATA instructions, most from a thread with a 256 KB stack.

Compared outside the repository, against a console program that runs the C# as `HavokScript.Load` does. Text and full error message had to be equal; for files that can't be read, only that both fail. "Ends only in Rust" are the circles where the C# was stopped after 1 to 3 seconds. "Frontiers" are files where the C# loses blocks of a dominance frontier (see luadec.md): text or IR differs, and all of them were equal with only that method of the C# corrected. How many of them differ in the text can change from run to run (see luadec.md).

| Set | Files | Same text | Same error | Can't be read | Printer fails | Ends only in Rust | IR dumps | Frontiers |
|---|---|---|---|---|---|---|---|---|
| Scripts in the style of the games: AI goals and `…_onUpdate` functions with `env`, `act`, long `elseif` chains | 10,771 | 9,078 | 1,686 | | | | 335,802 | 35, 7 in the text |
| The same mixed with random statements (loops, tables, closures, locals) | 14,941 | 11,692 | 3,245 | | | | 460,685 | 21, 4 in the text |
| Random programs of any kind | 8,168 | 5,699 | 2,449 | | | 19 | 233,491 | 15, 1 in the text |
| Random instructions, 6,000 files with odd constants and names | 15,000 | 3,145 | 10,894 | | | 961 | 257,886 | |
| Random control flow | 4,000 | 3,336 | 607 | | | 57 | 123,699 | |
| Damaged files, 12,000 of them with IR | 30,000 | 10,805 | 13,796 | 4,506 | 171 | 535 | 208,419 | |

- The 30,000 damaged files are 187 more than the columns add up to. 184 count so many parameters that the C# ran out of memory (it had 2 GB). 3 have the version of Lua 5.3, which is an error in both, with another message.
- 43,289 functions of 4,470 programs were also decompiled on their own, with the same results, except one with a frontier. In 17 more programs the C# doesn't end for one of the functions, and Rust returns an error.
- Another 12,232 programs were compared before the last changes to the core, with the same outcome, and so were the first 6,000 damaged files and 3,000 of the random instructions. Of those, the 25 files that differed were compared again.
- Errors in the scripts and programs come from the bugs above: up-values of up-values (most of them), CLOSE, `...` as the last argument, `repeat`, and in about 3 % of the files instructions that the C# doesn't know, on purpose. Some texts are warnings only. There the IR comparison is what counts.
- `luadec_core` and `luadec_passes` have the same tests as before, and they pass.

Time in release builds on a shared machine with 4 cores, one process, C# including its start-up for the first file:

| Script | C# | Rust, best of three |
|---|---|---|
| 3,000 functions `State…_onUpdate`, 1.7 MB of bytecode | 2.2 s | 366 ms |
| 6,000 statements in one function, half of them `if` | 5.6 s | 119 ms |
| 300 `elseif` branches with an `if` in each | 1.2 s | 16 ms |
| 700 | 12.6 s | 60 ms |
| 3,000 | not done after 120 s | 529 ms |

Those took up to 86 MB of memory.

## Only as right as our reading of the C#

The files the tests use follow the C#, so these can't be proven by them:

- The file layout: what the fields are that the C# skips, line numbers and debug information always being there with counts of 0, and that a string of length 0 is no string.
- GETGLOBAL_MEM with a DATA after it, DATA after other instructions, and that DATA has no meaning except after CLOSURE.
- That the _R1 forms do the same as the plain ones. The test files have them wherever the instruction before sets the register, which is a guess.
- That a value of `and`/`or` is tested in the register where it ends up, since the C# has no TESTSET.
- The counts of VARARG, SETLIST and TAILCALL_I with B = 0, as in Lua 5.1.
- A of the DATA after a CLOSURE (1 for a register is from a comment in the C#; 2 for an up-value is a guess, and the C# doesn't look at it).
- Where the debug information has the names of loop variables.
- That the file counts only the parameters up to the last one used. A comment in the C# says so.

To try with real files (Elden Ring, Nightreign and Dark Souls 3 `action/script/*.hks`; the C# application says that all but two of those are compiled):

1. Decompile every file with the C# application and with `luadec_hks::decompile`, and compare text and error message. If one differs, `dump_ir_passes` shows the first pass that does.
2. Count the instructions in them. Any that the test files lack, or that are used in another way, are worth a fixture. Most interesting are CLOSURE with its DATA in functions within functions, VARARG, SETLIST and TAILCALL_I with B = 0, and SETFIELD with constant 0.
3. A file with debug information, for the names of loop variables.
4. The largest `c0000.hks`, for the time it takes and for functions with 97 blocks or more. There the C# can lose a dominance frontier and give another text than Rust, which is then a difference to expect. What it gives also depends on what it decompiled before: two scripts of the comparison gave the right text in one run and an error in ssa-transform in another. So if only the C# fails, run it on that file again.
5. Nightreign's `c0000.hks` (`heroFootOffsetTables`) and DB_NT's `c9997.hks` (`g_TransController`), which a comment in `FunctionPrinter.cs` names for a SETLIST apart from its table. Fixture `tables` has that shape (`idleEvents`).
