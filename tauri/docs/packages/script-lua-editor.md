# script-lua-editor: the Lua Editor

`ed-lua/src/editor` and `ui/src/editors/lua`: the project's binders with AI scripts (`.luabnd`), a script as text, new, copied and
deleted scripts, and the tools Global Search and Act Outline. C#: `LuaEditorScreen.cs`, `Data/LuaBank.cs`, `Framework/LuaScriptCommands.cs`,
`LuaScriptStructure.cs`, `LuaDefinitionIndex.cs`, `LuaCompletionSource.cs`, `LuaHoverDocs.cs`, `GUI/LuaFileList.cs`, `LuaScriptView.cs`,
`Tools/LuaGlobalSearch.cs` and `LuaOutline.cs`. What reads and writes Lua itself is in `sb-lua` ([Lua](../handover/lua.md)).

## Where

- `containers`: `LuaBank`, a part of the project, with the binders and their scripts. A script's bytes, its text and what was parsed of it are
  kept apart: the text is made when it is first asked for. `loading`: the tasks that read a binder and decompile. `saving`: one file for each
  changed binder, with the `.luagnl` made again.
- `actions`: the steps of the undo history. An edit of a text is one; a new, copied or deleted script is one too, with its goals and the
  constants in `goal_list`.
- `view`: what is shown. There is one view. `files`: the list. `script`: the text for the page, and an edit of it.
- `library`: what `aicommon` and each binder define. `suggest` and `hover` use it, and Ctrl+click.
- `structs`: planning and doing new, copied and deleted scripts. `search`, `outline`: the tools.
- The page: `Script.svelte` wraps the kit's code editor, `Dialogs.svelte` asks for new, copied and deleted scripts, for both panels.

## Commands and lists

| Name | What it is |
|---|---|
| `lua/files` | Tree: kinds, binders, scripts. `files.rs` names the cells |
| `lua/view` | All that is shown, with the line that was last jumped to |
| `lua/view/open` | Task: reads the binder and the script that are shown |
| `lua/view/{search,show-line}`, `lua/files/unfold`, `lua/open` | Changes of the view and the list |
| `lua/script`, `lua/script/apply` | The text with its problems; an edit, with the revision that it was typed over |
| `lua/names/read` | Task: reads the library and the binder of a script, for the next three |
| `lua/suggest`, `lua/hover`, `lua/definition/go` | Suggestions, what a word means, where it is defined |
| `lua/new/{prepare,id,plan,apply}`, `lua/delete/{plan,apply}` | New, copied and deleted scripts: first what it would do, then the step |
| `lua/search/{run,state,clear,fold}`, list `lua/search` | Global Search, a task whose results grow |
| `lua/outline` | What a script defines and uses |

Link: `lua/select/<binder>[/<entry>[/<line>]]`.

## Different on purpose

- New, copied and deleted scripts are one step that can be undone. In C# only the lines in `goal_list` can.
- The history is the editor's, as in the other editors. In C# each script has its own.
- An edit that was typed over a text that changed meanwhile, such as by an undo, is refused and stays in the editor. C# overwrites the change.
- The decompiler's warning "SSA live range interference" also marks a script as incomplete, since code can be missing there too.
- The animations of Act Outline open on the character that the script's goal belongs to. C# takes the one in the AI Simulation.
- The script is in the middle, where C# has the viewport, until that is there.
- Compile on Save works on every system; the C# has it on Windows only.
- Undo, redo and save have no buttons over the script. They are in the menus and have their keys.

## Left to others

The AI Simulation and all that belongs to its viewport: script-lua-viewport.

## Tests

`cargo test -p ed-lua --test editor`, `pnpm vitest run src/editors/lua` and `e2e/script-lua-editor.spec.ts`, which goes from opening a
project to the saved and deleted files with `tests/fixtures/ui_project`. The files in it are made up, by
`UPDATE_FIXTURES=1 cargo test -p ed-lua --test editor`. Nothing was compared with the running C# program.

## To check with real files

- Elden Ring or Nightreign: the list with who uses each goal, and a battle script as text, are as in the C# program.
- An edited script, saved as text and saved compiled, runs in the game.
- A copy of a battle goal under a new ID works for an NPC whose `battleGoalID` is set to it.
- The first Global Search over all scripts: how long it takes, and that the window stays usable.
