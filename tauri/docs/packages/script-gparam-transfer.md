# script-gparam-transfer: copy, paste, import and export

`ed-gparam/src/transfer` and `ui/src/editors/gparam/transfer`: files, groups, fields and values go to the clipboard or a JSON file
and from there into the selection. C#: `Tools/Transfer/`, `Tools/GparamJSON.cs` and `GparamDataTransferTool.cs` of the GPARAM Editor.
The text is the same in both programs, so data can go from one to the other.

## Where

- `json`: a file, group, field or value as the JSON of the C# program. `payload`: the envelope around it (format, kind, game, where it
  is from), and what older versions exported without one.
- `paste`: what is taken from a selection, what pasting would do or why it can't be done, and doing it as one step of undo.
- `mod.rs`: what each view has loaded, one for Paste and one for the tool, and the commands.
- The page: `actions.svelte.ts` has what the menus, buttons and keys of the lists start, `modes.ts` the settings for how each kind is
  pasted, `PasteDialog.svelte` Paste Special and Import, `DataTransfer.svelte` the tool.

## Commands and lists

| Name | What it is |
|---|---|
| `gparam/transfer/{copy,export}` | Tasks: `{ view, kind }` to the clipboard, or with `path` to a file |
| `gparam/transfer/load` | Task: reads the clipboard or a file for `place`, `Paste` or `Tool`, and gives its id |
| `gparam/transfer/check` | What `apply` would do with the selection as it is: an error, a warning, a description, a question to ask first |
| `gparam/transfer/apply` | Edit: `{ view, place, id, mode }`. Without a mode that of the settings. Refused when other data was loaded since |
| `gparam/transfer/{loaded,clear,copy-loaded,save-loaded}` | What a place holds: its description, forgetting it, taking it elsewhere |
| `gparam/transfer/items` | List: what the tool holds, an entry for each |

## Different on purpose

- Paste Special and Import are dialogs over the page: in C# the selection can be changed while they are open. The tool is for that.
- Values that go into a file without times of day (before Sekiro) lose them at once, and get other IDs where two would be the same.
  C# keeps the times until the file is saved, and then has two values of one ID.
- For fields of Dark Souls II the text has an empty name where C# writes none, and for groups an empty list of comments. Both read
  either.
- A number that is infinite or not a number is refused with the reason, as JSON has no such numbers. C# fails with an exception.
- Text fields keep Ctrl+C and Ctrl+V for themselves.

"Merge from File" of the tool belongs to script-gparam-merge.

## Tests

`cargo test -p ed-gparam --test transfer` compares copies, texts (also of older versions, and broken ones) and pastes with what the C#
classes do (`parity-app/Generators/ScriptGparamTransfer.cs`). When this was written 300 random pastes were compared; the fixture has
fewer, as each takes a while. `pnpm vitest run src/editors/gparam` and `e2e/script-gparam-transfer.spec.ts` are about the page.

## To check with real files

- A group copied in the C# program can be pasted here, and the other way round.
- A whole GPARAM exported from one map and pasted into another shows in the game.
