# Port: lua50-compiler

What the agent that wrote it reported, corrected after the check (lua50-compiler-check.md).

## Crate

sb-lua, module `lua50_compiler`

## Ported

- `src/DSLuaDecompiler/LuaCompiler` (`Lua50Compiler.CompileSource`), and in place of the `lua502.dll` it calls, Lua 5.0.2's own compiler from its C source: llex.c (`lex.rs`), lparser.c (`parser.rs`), lcode.c (`code.rs`), lopcodes.h (`opcodes.rs`), ldump.c (`dump.rs`) and what they need of lobject.c (`object.rs`: chunk names in messages, table sizes, numerals). Used by `LuaCompile.ToBytecode`, for the Lua Editor's Compile on Save.
- What the compiler needs of the rest became ordinary Rust: strings are byte strings (lstring.c), the constant table is a map (ltable.c), the input is a slice (lzio.c, lauxlib.c), an error is a `Result` (ldo.c). Lua's limits on arrays (lmem.c) are kept where a source can reach them.

## Not ported

- **Item:** Loading bytecode (lundump.c), which Lua does when a source starts with an escape character **Reason:** The application can't get there. `LuaBank` only compiles a text that `LuaParser` found valid (`SaveProblem`), and an escape character isn't valid. Lua's message is given for what only starts with that character ("bad signature in ...", "unexpected end of file in ..."), and real bytecode is refused as "already compiled: ..."
- **Item:** `LuaCompile.EscapeTrailBytes` and `CanReopen` **Reason:** They belong to the application and need its lexer, parser and decompiler (the other parts of sb-lua). `compile` takes bytes as they are, so the caller must double the trailing backslash bytes of Shift JIS characters in quoted strings first
- **Item:** "not enough memory" **Reason:** Depends on the machine
- **Item:** `luaU_print`, the interpreter and the libraries that are also in the DLL **Reason:** Nothing calls them

## C# bugs

- **Where:** lua502.dll (`assignment` in lparser.c) **Problem:** Calls itself for every variable on the left side of an assignment without a limit. Somewhere between 8,000 and 12,000 variables (`a,a,a,... = 1`) the stack overflows and the whole program ends **Handled by:** A loop. Every such assignment ends in "function or expression too complex", as shorter ones do in the DLL
- **Where:** lua502.dll (`luaK_concat` in lcode.c) **Problem:** Walks through all jumps to a place for each one that is added, so the time grows with the square of their number: 40,000 `elseif` in one statement take the DLL 5 seconds, 100,000 take 30 **Handled by:** Remembers where each list ends. The bytecode is the same, and 100,000 take less than 0.1 seconds in a release build
- **Where:** `Lua50Compiler.CompileSource` **Problem:** Reads at most 1000 bytes of a message, which can end in half a character **Handled by:** Kept

## Quirks of the DLL that are kept

Lua's C source doesn't show the first four; they were found by comparing with the DLL. Its C runtime is linked into it, so they don't depend on Wine or on the Windows version.

- Only ASCII characters are letters, white space or control characters. Bytes above 0x7F outside strings and comments are tokens of their own, and messages show the single byte.
- A numeral keeps its first 768 digits; the rest count as zeros. This decides which way a number just above the middle of two others goes.
- An exponent beyond 5200 or -5200 gives infinity or zero, even if thousands of digits make up for it.
- A number exactly halfway between two others goes to the even one, except where the fraction has 8 or 9 decimals and its numerator times 2^8 or 2^9 needs more than 32 bits: that goes up. An example is `31909950893850.158203125`. The likely reason is the runtime's division, which leaves a zero that isn't recognised as one.
- `.2.3` is one malformed number, but `1.2.3` is two numbers.
- 0 and -0 share a constant within a function, whichever comes first.
- Items with a key in brackets don't count for a table's initial size.

## Deliberate differences

- `CompileError::message` has the bytes that Lua gives; `Display` reads them with the settings of the application's `LuaLexer.ShiftJis`. That differs from `sb_io::encoding::decode_shift_jis`: what isn't a character, or is one that Shift JIS writes with another code (the NEC and IBM duplicates in rows 87, ED, EE and FA), becomes '?'. **The ports of LuaLexer and LuaDecompile need the same when they read a script.**
- Bytecode as source, long assignments and long jump lists: see above.

## Api

```
mod lua50_compiler {
  fn compile(source: &[u8], chunk_name: &[u8]) -> Result<Vec<u8>, CompileError>  // chunk_name as "@100000_battle.lua"
  struct CompileError { pub message: Vec<u8> }                                   // Display, Error, Clone, PartialEq
}
```

Not limited by the thread it runs on: Lua's own limit of 200 nested levels takes at most about 400 KB of stack in a debug build and 130 KB in a release build.

## Changed existing

- `crates/sb-lua/src/lib.rs`: the module's line

## New dependencies

None. The crate's sb-io and serde_json (tests) were there.

## Tests

`cargo test -p sb-lua --locked`: 8 tests, all pass. Clippy with `-D warnings` and `cargo fmt --all --check` are clean.

- `tests/lua50_compiler.rs`, 4 tests. 1,732 fixture cases give the DLL's bytecode (1,031, of which 243 longer than 280 bytes are stored as length and hash) or its message (701). One test checks that every message of llex.c, lparser.c and lcode.c is among them, but for the two under Unverified.
- `tests/lua50_compiler_damaged.rs`, 4 tests. A script cut at every byte, 20,000 random changes to it, 32 kinds of deep nesting and long assignments on a thread with 1 MB of stack, and 100,000 jumps to one place, also with loops between them: nothing panics, overflows or takes long.

Compared with the DLL outside the repository, without a difference in the end. "The final code" is the code before the check, which made its own comparison:

| Sources | Number | Of them with the final code |
|---|---|---|
| Lua 5.0.2's own `test/*.lua` and `etc/*.lua` | 22 | 22 |
| Random programs, valid and damaged (37% to 50% compile) | 760,000 | 100,000 |
| Damaged versions of the fixture scripts and of Lua's tests (about 10% compile) | 420,000 | 120,000 |
| Random numerals | 1,800,000 | 200,000 |
| Numbers halfway between two others | 212,000 | 0 |
| Sources around the large limits (jumps, constants, items, functions) | 372 | 372 |
| Single probes, with every byte in every kind of place | 420 | 420 |

The differences found on the way were `.2.3`, and the first digits, exponents and halfway numbers listed under the DLL's quirks. Only bytecode as source and assignments too long for the DLL still differ, on purpose. `Display` was compared with .NET's decoder for 300,000 random strings.

Deliberate mistakes in the port, 66 in all, were used to check the tests. Those that no test noticed led to more cases, and one showed that a line wasn't needed. Two still went unnoticed, because they change nothing: the order in which two registers are freed, and whether a value already in the first free register is moved to it again. The check made others, and found gaps.

## How the fixtures are made

`parity-app/Generators/ScriptLua50Compiler.cs` calls `LuaCompiler.Compilers.Lua50Compiler` directly, so it needs Windows x64.

On Windows: `dotnet run --project tauri/parity-app -c Release-win -p:Only=ScriptLua50Compiler -- ScriptLua50Compiler` (not tried).

Elsewhere, with Wine (this is how they were made, from the repository's root on Linux). The project file needs no change; only the DLL has to be copied, because an application build for Linux leaves it out:

```
AB=<output folder of an earlier build of parity-app>/release-linux
OUT=<a folder outside the repository>
dotnet publish tauri/parity-app/Smithbox.ParityApp.csproj -c Release-win -r win-x64 --self-contained true \
  -p:Only=ScriptLua50Compiler -p:AppBinaries=$AB --artifacts-path $OUT/art -o $OUT/publish
cp src/DSLuaDecompiler/LuaCompiler/LuaNative/lua502.dll $OUT/publish/
WINEDEBUG=-all wine $OUT/publish/Smithbox.ParityApp.exe ScriptLua50Compiler
```

It writes to the repository through Wine's Z: drive, so both must be on that drive (they are by default). `XDG_RUNTIME_DIR` must exist.

## Unverified

- The DLL only ran under Wine, on Linux x64. Nothing was run on Windows itself, neither the DLL nor the Rust.
- No game scripts were available. The AI-style scripts in the fixtures were written for them.
- "too many lines in a chunk" and "code size overflow" need sources of about 2 GB. Both are in the code, but no test reaches them.
- Whether the games load a script compiled from edited text isn't part of this: the bytecode is the same as the C# application's, which is all that was checked.
