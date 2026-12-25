# script-tae-massedit-ui: the Mass Edit tool of the Time Act Editor

`ui/src/editors/tae/tools/mass-edit`: finds events or animations and changes, deletes, adds to or copies all of them as one step. C#:
`Tools/MassEdit/TimeActMassEditTool{,.Edit,.Create,.Duplicate,.Delete}.cs`. What it does to the time acts was there already, with its commands:
[script-tae-edit](script-tae-edit.md).

## Where

- `MassEdit.svelte`: the tool with its two tabs. `Find.svelte`: scope, filter and matches. `Edit.svelte`: the action, its inputs, and what it will do.
- `Steps.svelte`: the steps, for matches and for new events. `Skips.svelte`: what is left out, by why.
- `state.svelte.ts`: the inputs, kept for each view as those of a search. `editOf` makes the order for Rust from them.
- A plan is asked for whenever the order is another (`form.asked`). The state of the find comes with the order that its plan is for, so Apply is never
  there for an older one.
- In the search, "Send to Mass Edit" finds its results again here (`MassEditForm.load`).
- `tae/found/show` also takes the rows of `tae/mass-edit/plan`.
- `$lib/kit`: `Combo` got `typed`, for a text that is a value itself, and `note`; `Section` got `open`, the eye of `GUI.ConditionalHeader`;
  `VirtualList` got `count`.

## Different on purpose

- Fields apply when they are left, so the changes are worked out then and not at every key.
- Enter in the list of event types or fields takes the first that matches, and the typed text only when nothing does.
- Matches of a source that isn't shown any more stay, with the warning that they are old. C# drops them.
- A refused time or ID offset is told with the reason from Rust, with the same texts.
- A chosen field shows its internal name behind its own in the closed list too.

## Tests

`pnpm vitest run src/editors/tae/tools/mass-edit` and `e2e/script-tae-massedit-ui.spec.ts`, which goes from a search to shifted, added, copied and
deleted ones. The files are those of script-tae-ui-lists. The window was compared with C# only by reading.

## To check with real files

- Find an event type in all sources of Elden Ring: matches come in while it searches, and the tool can be used meanwhile.
- Change a parameter of a few thousand events: the changes are listed soon after each step, and one undo takes all of it back.
- Copy animations with an offset and save: the game loads the character.
