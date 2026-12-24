# script-esd-code: the Code window of the ESD Editor

`ed-esd/src/tools/code` and `ui/src/editors/esd/tools/{Code.svelte,language.ts}`: an ESD as one script, which can be edited. C#:
`Framework/EsdCode*.cs` and `GUI/EsdCode*.cs`. The machines, the edits and the undo are in [script-esd-core](script-esd-core.md), the
other panels in [script-esd-ui](script-esd-ui.md).

## Where

| File | What it is |
|---|---|
| `names.rs` | What commands, functions, machines and values are called |
| `write.rs`, `read.rs` | An ESD as text, and back, with the first mistake or the warnings |
| `hover.rs` | What a name or a value under the mouse is |
| `mod.rs` | The commands, and what a script changes |

`lib/script-window/ScriptWindow.svelte` is what this window and that of the EMEVD Editor share: the bar with the count, mistakes and warnings,
applying when the script is left, and the caret that goes with the other panels. An editor gives it a language and its commands.

`sb_core::script_docs` reads the hover texts of `Assets/{ESD/Docs,HAVOK/Script Docs,LUA/Docs}`, also for the HKS and Lua editors.

## Commands

| Name | What it is |
|---|---|
| `esd/code/words` | Names of commands and functions, for the colours and suggestions |
| `esd/code/text` | The ESD of a view, with the lines of its machines and states. `inexact`: it can't be edited as a script, with the reason |
| `esd/code/apply` | A script into the ESD, as one step of the undo. Answers with a mistake, or that the ESD changed in between |
| `esd/code/write-comments` | Comments of a script go into the project's file |
| `esd/code/select`, `esd/code/follow` | The caret went to a state; a `goto` or a call was clicked with Ctrl |
| `esd/code/hover` | The explanation of a word |

## Different on purpose

- States and commands that a script leaves as they were keep their ids, so the selection and an undo in other panels still fit. C# makes the
  machine anew.
- Blocks nested more than 250 deep are only shown. C# ends with a stack overflow.
- When commands are shared by several places and the comment is changed at one, that change counts. C# takes the last place.
- A carriage return inside a line isn't part of a name.

## Tests

`cargo test -p ed-esd --test code`, `pnpm vitest run src/editors/esd` and `e2e/script-esd-code.spec.ts`. The fixtures in
`tests/fixtures/esd_code` are made with the C# code by `parity-app/Generators/ScriptEsdCode.cs`: random edits of scripts, with what C# made of
them. `ESD_EDITS` and `ESD_SEED` give longer runs; two with 165,000 edits each differed only as said above.

## To check with real files

- The largest talk scripts of Elden Ring open in the window without a wait, and typing in them is smooth.
- An edited script is applied and saved, the C# program shows the same, and the game runs it.
- No ESD of the game is refused as `inexact` here that the C# program lets you edit.
