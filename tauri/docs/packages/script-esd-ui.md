# script-esd-ui: the page of the ESD Editor

`ed-esd/src/{ui,tools}` and `ui/src/editors/esd`: views with the binders of talk scripts and the other state machines, the machines of an
ESD, a machine as blocks, the properties of what is selected, and the tools Search, Used By, Palette and Event Flags. C#: `EsdEditorScreen.cs`,
`GUI/`, `Tools/` and `Framework/EsdEditCommands.cs`. The files, the edits and the undo are in [script-esd-core](script-esd-core.md).

## Where

- `ui/views`: `EsdViews`, a part of the project. A view has a container, a file, a machine, a block, what is unfolded, the way back and a search
  for each list. `EsdEditor::navigate` and `reveal` go through it, so links and an undo show what they are about.
- `ui/lists`: files and machines. `ui/states`: the blocks of a machine, one state after the other or as code; `ui/chips`: the parts of an
  expression. `ui/details`: the properties, one value, and an expression as text. `ui/edits`: all edits of blocks and machines.
  `ui/files`: new, copied, renamed and deleted ESDs and binders. `ui/roles`: what a value refers to.
- `tools/search`, `tools/callers`: lists of blocks. Selecting a row shows the block in the view.
- The page: `panels.ts` registers it, `shared.svelte.ts` has what all panels of a view share, `format.ts` the colours and what is worked out from
  rows, `menus.ts` the menus. `States.svelte` places the blocks and has the mouse, the keys and the comments; `Block.svelte` is one of them.
  `testing.ts` is a machine for the tests.

## Commands and lists

| Name | What it is |
|---|---|
| `esd/view-files` | Tree, with `{ view }`: kinds, containers, ESDs. `lists.rs` names the cells |
| `esd/view-machines` | List, with `{ view }` |
| `esd/views`, `esd/view` | The open views; all that a view shows |
| `esd/view/{open,close,activate,search,select,go-state,go-machine,back,unfold}` | Changes of the views |
| `esd/view/open-container` | Task: reads the container that a view shows |
| `esd/view/states` | The blocks, with what the search leaves |
| `esd/details`, `esd/value`, `esd/text` | The properties; one value; an expression as text, checked while typing |
| `esd/choices`, `esd/catalog` | The states and machines to lead to; the commands and functions of the game |
| `esd/block/edit`, `esd/machine/edit` | All edits. The kinds are in `EsdBlockEdit` and `EsdMachineEdit` |
| `esd/name/{suggest,check,use}`, `esd/file/delete`, `esd/container/delete` | New, copied, renamed and deleted files |
| `esd/search/{run,state,asked,take}`, list `esd/search` | The search, which is a task. `asked` and `take` are for links |
| `esd/callers`, list `esd/callers` | The commands that run the machine of the view |

A block is `{ block, state }`: the id of a state, command or condition, and the state it is shown in, since states can share conditions.
Between Rust and the page the path in an expression names a value in it.

Links: `esd/select/<container>[/<file>[/<machine>]]` and `esd/search/<value>`, which the EMEVD Editor uses for its event flags.

## Different on purpose

- What is typed and refused stays in its field, with the reason under it. C# only writes it to the log.
- A command that is chosen as a call in the box "Insert Command" has no arguments, and one of the palette has all that the machine reads, as in C#.
- A list that a search leaves empty says so.
- A binder is read in a task with its name shown; C# stops until it is there.

## Left to others

- The Code window: [script-esd-code](script-esd-code.md). Merge: script-esd-merge.

## Tests

`cargo test -p ed-esd --test ui`, `pnpm vitest run src/editors/esd` and `e2e/script-esd-ui.spec.ts`, which goes from opening a project to the
saved file with `tests/fixtures/ui_project`. The files in it are made up, by `UPDATE_FIXTURES=1 cargo test -p ed-esd --test ui`. Nothing was
compared with the running C# program.

## To check with real files

- A talk script of Elden Ring as blocks, nested and one after the other, looks as in the C# program and scrolls without gaps.
- Values show the names of params, texts and flags, and their links lead there. A flag in an event script finds the talk scripts that use it.
- A value, a test as text, a new state and a branch are edited, undone and saved, and the game runs the script.
- A talk ESD is copied under another ID, and an NPC with that talk ID uses it.
- The same with Demon's Souls, where some edits are refused.
