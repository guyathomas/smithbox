# Handover: Lua

Written on 2026-12-23 for an agent that knows nothing of the sessions before. It covers everything about Lua scripts: the
AI scripts of the games (Lua 5.0) and the behavior scripts (`.hks`, Havok Script, a kind of Lua 5.1).

## State

Every package below is written, compared with the C#, and checked by a second agent. Nothing is half done.

| Package | Where | Pull request |
|---|---|---|
| script-lua50-compiler | `crates/sb-lua/src/lua50_compiler` | 29, merged |
| script-lua-lang | `crates/sb-lua/src/lua_lang` | 37, merged |
| script-luadec-core, script-luadec-passes | `crates/sb-lua/src/luadec_core`, `luadec_passes` | 72 |
| script-luadec-hks | `crates/sb-lua/src/luadec_hks` | 72 |
| script-lua-sim | `crates/ed-lua/src/sim` | 72 |

The reports are in `docs/formats`: `lua50-compiler`, `lua-lang`, `luadec`, `luadec-hks` and `lua-sim`, each with a `-check`.
What the two decompiler checks say about merging their branches is done, in pull request 72.

No part of the app uses any of this yet. There is no page, no command and no `register`.

## What to call

| To do | Call |
|---|---|
| Open an AI script as text | `lua_lang::decompile::to_text(data, readable_names)` |
| See whether code is missing from the text | `lua_lang::decompile::is_incomplete(text)` |
| Save as bytecode | `lua_lang::compile::to_bytecode(text, entry_name)`; `can_reopen(bytecode)` says whether that would open again complete |
| Names for the `.luagnl` | `parse(text).globals` for text, `decompile::bytecode_globals(data)` for bytecode |
| Syntax tree, problems, goals, references | `lua_lang` (`lua-lang.md`, "Api") |
| Open a `.hks` file as text | `luadec_core::LuaFile::read`, then `luadec_hks::decompile`, after removing the DCX |
| Acts, chances, interrupts, a simulated fight | `ed_lua::sim` (`lua-sim.md`, "Api") |

## Next step

1. **script-lua-editor** (wave 4, in `ed-lua`): the page, the commands and `register`. `lua-sim.md`, "For the packages on top", lists the
   commands it needs from the simulation. It also needs:
   - Texts in `assets/Localization` for two new keys. `LUA_Syntax_Too_Deep`: its English is in `LuaMessage`.
     `LUA_Situation_Too_Much`: "The script does too much to be followed to its end".
   - serde's traits, or types of its own, for what goes to the page. None of the types here have them.
   - `ed-lua` in the workspace's dependencies, in `headless::register` and in the README's table.
2. **havok-behavior-scripts** (wave 4) uses `luadec_hks` for the script view of the Havok Editor.
3. **script-lua-viewport** (wave 5): the character that acts out the simulation. It implements the traits `LuaScene` and `LuaNpcState`,
   and carries out what comes back as `LuaSimAction`.

Before any of these, if game files are at hand: do what "Not verified" says for the decompilers. A mistake there is easier to find
without an editor around it.

## What other packages have to know

- `is_incomplete` doesn't know the warning "SSA live range interference", as in the C#. Code can be missing there too, so an
  editor should look for that text as well before it lets someone save.
- The syntax check accepts a few things that Lua refuses: Japanese names of variables, a call whose `(` is on the next line, `break`
  outside a loop. The error then comes from `to_bytecode`.
- Decompiling runs on a thread of its own with a large stack, and may take seconds for a file made to be slow (8 s and 1.2 GB for a few
  MB). Run it as a task and not under the project's lock.
- Lua texts are Shift-JIS with rules of their own: use `lua_lang::shift_jis`, not `sb_io::encoding`. 398 byte pairs are read as `?`, as in
  the C#, so saving such a script loses them.
- The simulation needs a scene for some calls and must get none for others while there is no character. `lua-sim.md` says which.

## C# bugs that were kept

They decide the text that users see, so changing them is the maintainer's choice:

- `while true do … end` and `repeat … until` are almost never decompiled. The function becomes a list of warnings.
- In Havok Script, `return g(h())` loses its arguments, `{f()}` becomes `f()`, and `local M = {} M.__index = M` comes out wrong, all without a
  warning.
- Strings are written without escapes, so some texts don't parse.

One C# bug was not kept: in functions with 97 blocks or more, the C# can give a wrong text, or another one each time
(`BitSetArray.CopySetIndicesToSpan`). When a real file differs, look at this first: run the C# on that file alone, several times.

## Not verified

No file of a game was ever read. For Havok Script there wasn't even a compiler, so its test files follow what the C# reads. If
the C# reads a field wrongly, so does the Rust, and no test shows it.

For the maintainer, with real game files:

- Once there is a Lua Editor: AI scripts of Dark Souls 3, Sekiro, Elden Ring, Nightreign and Armored Core VI show as text, and the same ones
  as in the C# app are marked incomplete. Rests on it: Lua Editor, simulation.
- One of them, saved compiled, opens again and runs in the game. Rests on it: saving compiled scripts.
- Once the Havok Editor shows scripts: the `action/script/*.hks` files of Elden Ring, Nightreign and Dark Souls 3 give the same text as in the
  C# app. `luadec-hks.md` ends with a list of what to look at.
- Once there is a battle view: the chances of an enemy's acts are the same as in the C# app. Rests on it: simulation.

An agent with game files can do the first and third without any editor: run both programs over all scripts and compare. The C#'s own
check of this kind compiled the text of every Elden Ring script again, and 637 of 638 gave the original bytecode.

Other gaps:

- The tests of both crates ran on Linux, and as Windows programs under Wine. Nothing ran on Windows itself.
- The simulation never ran with a real viewer, character or animation. Params of Dark Souls II, Nightreign and the first Dark Souls weren't tried.
- The connections between the language tools, the compiler and the decompiler were compared with the C# only by the agent that wrote them.

## Traps

- The C# compiler is a Windows DLL (`lua502.dll`). It runs on Linux under Wine through `tools/dllhost`. Wine aborts with "free(): invalid
  pointer" while `/run/user/0` is missing.
- `tests/fixtures/luadec_*/…programs.json` are inputs of the generators, because their bytecode comes from that DLL.
- The C# decompiler never ends for some files and ends its process for others, so a comparison has to restart it. `oracle.sh` does.
- A C# console program that uses the Lua classes throws in `LOC.Get` until it sets
  `StudioCore.Application.Startup.Current = new() { Program_Language = "English", SetProgramLanguage = true }`.
- The fixtures of `sb-lua` are close to the limits set for them: 590 of 600 KB for Lua 5.0, 444 of 450 KB for Havok Script, 348 of 350 KB for the
  language tools.

## Tools for comparing

The branch `claude/handover-check-tools` (`lua/tools`) has the sources of the programs that compared the Rust with the C# at scale: generators of scripts, programs that
damage files, C# programs that write what the C# says, and Rust ones that compare. They aren't needed to build or test
anything. They were written for one machine, so paths such as `/home/user/lua-ref` have to be changed.

| Folder | For |
|---|---|
| `compiler`, `dllhost` | the Lua 5.0 compiler against `lua502.dll` |
| `lang` | the language tools |
| `decompiler` | the Lua 5.0 decompiler. `check` is the second agent's. Start with `run_set.sh`. |
| `hks` | the Havok Script decompiler. `chk` is the second agent's. `hksc` is a compiler made for the tests. |
| `sim` | the simulation. `second` is the second agent's. |
| `wire` | `to_text`, `bytecode_globals` and `can_reopen` |
