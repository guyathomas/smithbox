# Check: lua-lang

What the agent that checked it reported.

## Problems

- **Where:** src/lua_lang/names.rs, numbering of new names **Problem:** The work grew with the square of the script's size when it has many names like `dist2`, `dist3` … and many functions that each need the next one. A script of 3.9 MB took 195 s in a release build; it takes 0.5 s now. The report said no such work was left. `large_scripts_take_no_longer_than_their_size` has the case, and fails with the old code. **Fixed:** true
- **Where:** src/lua_lang/chars.rs, parser.rs, source.rs **Problem:** Three things the later packages need were missing or private: .NET's kinds of characters (LuaSituation.LooksLikeConstant and LuaHoverDocs.Receiver ask for them, and Rust's own answers differ), the line of a node, and a token's text without a parse. `chars` is public now, and `LuaParseResult::line_of` and `LuaSource::text` are new. **Fixed:** true
- **Where:** tests/lua_lang_hostile.rs, deep nesting **Problem:** 14 ways to nest were tested. Not among them: `elseif`, `else`, `for … in`, `f{…}`, `a:f{…}` (which need the most stack), methods, functions given to a field or a local, keys of tables, `return`, and the conditions and ranges of loops. Now 38 ways, up to 9,990 levels, on a 512 KB stack in a debug build. None overflowed. **Fixed:** true
- **Where:** fixtures and tests **Problem:** 37 small changes to the Rust went unnoticed that make a difference (see Tests). Among them: `and` with the priority of `or`, a function given to a local taken for a global, `self` and `arg` not being locals, constants of inner blocks used in functions, two bases that lead to the same new name, and in .NET's sort the case of three items and that of lists its quicksort gives up on. Added 6 scripts, 4 broken ones, 3 names, 6 lists to sort and some checks in Rust. **Fixed:** true
- **Where:** src/lua_lang/parser.rs DEEP_STACK, and the report **Problem:** One level of nesting was said to need less than 3 KB of stack in a debug build. Measured, it is up to 3.8 KB (`f{…}` and `a:f{…}`), and up to 0.7 KB in a release build. The thread has 8 KB for each, so nothing overflowed. Comment and report corrected. **Fixed:** true
- **Where:** the report, depth at which the C# overflows **Problem:** It said under 500 nested functions. On a 1.5 MB stack 500 work and 550 don't. The other depths I tried were as reported: 800 parentheses work and 900 don't, 3000 `..` work and 4000 don't, 500 `if` work and 700 don't. **Fixed:** true
- **Where:** the report, `StartsWith` **Problem:** It said the culture comparison differs for 65 letters and digits that aren't followed. Trying every one gave 27, all letters. **Fixed:** true
- **Where:** src/lua_lang/names.rs, `_arg0`, `_arg1`, `_arg2` **Problem:** `EndsWith` compares by culture in the C# as well, so it takes 105 digits of other scripts as 0, 1 or 2 (`f1_arg٠` becomes `self`). The Rust doesn't, and the report didn't say so. Shift-JIS has none of these digits, so no script that can be saved is affected. Now in the report. **Fixed:** false
- **Where:** src/lua_lang/structure.rs, `battle_template` and `logic_template` **Problem:** The C# turns a Windows line end inside the name it is given into `\n`, the Rust keeps it. The editor only passes names that are identifiers. Now in the report. **Fixed:** false
- **Where:** src/lua_lang/structure.rs, `remove_lines` **Problem:** The work grows with the number of ranges times the number of lines, as in the C#. The ranges are those a caller asks for, so few. **Fixed:** false
- **Where:** `LUA_Syntax_Too_Deep` **Problem:** The new key still has no text in the localization files, which are outside what this package may change. **Fixed:** false
- **Where:** C#, LuaSituation.cs line 1336 **Problem:** Eval's `IsCooldown` case looks up a source text without asking whether the function is aicommon's, as the cases around it do. The text then comes from the wrong script, or the place isn't in it. Found by reading, not run. Noted in the report for the package that ports it. **Fixed:** false

## Can the later packages be built on this

I read LuaBattleGoal, LuaScriptCommands, LuaDefinitionIndex, LuaCompletionSource, LuaOutline, the parts of LuaSituation, LuaBank and
LuaScriptView that touch scripts, and the Havok Editor's HavokScriptAnnotations, HavokScriptIndex and HavokScriptCheck. A trial
program outside the repository has the parts most likely to be hard, written on the public items only: reading table rows, the
odds chain, sub-goals and picker calls, replacing a number in the text, the definition index, the completion's methods, and the
Havok annotations. With the additions above, none of it had to look at the text by other means.

- A function of another script (aicommon) is kept as its parse result in an `Arc` and an id.
- LuaDefinitionIndex has to leave out definitions without a name.
- HavokScriptCheck uses none of this: it has regular expressions of its own and MoonSharp.

## Remaining risks

- No script of a game was available. The scripts compared are made up, or Lua 5.0.2's own test scripts.
- The calls into the compiler and the decompiler aren't in the code yet. The compiler's branch fits the code in "Left to wire up" from reading it. I compiled neither part.
- Nothing ran on Windows. The culture comparisons depend on the version of ICU .NET finds there, and the stack use can differ. The 8 KB for each level leave about twice what was measured.
- With a `Get` followed by one of 27 Arabic and other letters, the readable name differs from the C#'s. The comparison showed it once on the final code, in a script that can't be saved in Shift-JIS.
- The fixtures take 347,550 of the 350,000 bytes, so new cases need others to go. "many uses" was cut from 60 to 35 uses for this. The sort it was there for now has lists of its own.
- From the first report and still so: no serde traits, and .NET's sort exists twice, here and in sb-containers.

## Tests

Final state, run by me: `cargo test -p sb-lua --locked` gives 12 passed, 0 failed (7 in `tests/lua_lang.rs`, 4 in
`tests/lua_lang_hostile.rs`, 1 in `src/lua_lang/sort.rs`). `cargo clippy -p sb-lua --all-targets --locked -- -D warnings` and
`cargo fmt --all --check` are clean. The generator ran twice with the same result. Compared with the first agent's fixtures, all
cases are unchanged but "many uses", and `char_classes.bin` and `uppercase.bin` are identical.

Compared with the C#, with a generator and a description of my own (tokens, trees, problems, names, references and every public
function of LuaScriptStructure, also whether the C# throws):

| On the final code | Compared | Different |
|---|---|---|
| Random scripts, 3,900 of them valid | 12,000 | 0 |
| Scripts full of the decompiler's names | 10,000 | 1 (`StartsWith`, above) |
| Scripts full of IDs and constants, all valid | 6,000 | 0 |
| Deep nesting and long chains | 3,000 | 0 |
| Numbers written in odd ways | 10,500 | 0 |
| Damaged scripts | 12,000 | 0 |
| Damaged pieces of Lua 5.0.2's test scripts | 10,020 | 0 |
| Every sequence of up to three tokens | 60,880 | 0 |
| Names and IDs for the functions that take no script | 100,000 | 0 |
| Byte strings through Shift-JIS | 50,000 | 0 |

- Before my changes, with other seeds: 219,000 scripts of the first six kinds, the same 60,880 sequences, 830,466 scripts with every
  sequence of three tokens in 14 places, 200,000 names and 200,000 byte strings. No difference.
- Every character of the basic plane in 10 places (634,875 texts): 132 differ, all by the two culture comparisons above.
- The templates with a Windows line end in the name were left out after they showed the difference above.

Also checked, with temporary tools that aren't in the repository:

- 33 kinds of large scripts, up to 4.6 MB each (some up to 16 MB), in a release build. After the fix, the time grows in proportion for
  all of them, and a script of 4 MB takes less than a second for everything together.
- 398 pairs of bytes read as `?` that code page 932 knows, as the first report says.
- I made 177 small changes to the Rust, one at a time, all undone. The first agent's tests noticed 76 of the first 112, and with the
  cases added for those, 48 of the next 65. 15 of the other 53 change nothing that can be seen. 37 are noticed now. One is left: a
  function called `x` treated like SetCoolTime.
