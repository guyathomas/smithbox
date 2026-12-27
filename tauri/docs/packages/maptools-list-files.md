# maptools-list-files: load lists, entry file lists, part tokens and AI threads

Crate `ed-maptools`, module `list_files`, and `ui/src/editors/map/list-files/`: the tools Map Lists and AI Thread Info. C#:
`Tools/{Load List,Entry File List,Parts Token ID List,AI Thread Info}/*`.

## Where

- `store.rs` is what the four kinds share: a `ListFile` says how to read and write a type, and the store opens, edits, saves and reverts the
  files of that type. Each edit is a step in the history of the view.
- `load_list.rs` has the format, `load_lists.rs` its commands. `entry_lists.rs`, `part_tokens.rs` and `ai_threads.rs` have the others.
- `MapLists.svelte` has a tab for each kind that the project has. `FileTable`, `FileList` and `FileActions` are shared by the tabs and by
  `AiThreads.svelte`.

## Lists and commands

| Name | What it does |
|---|---|
| `map/list-files/kinds`, `open` (task), `save` (task), `revert` | What the project has, and reading, writing and dropping the changes of a kind |
| `map/load-lists/files`, `text`, `edit`, list `map/load-list` | The load lists by line or as text |
| `map/entry-lists/state`, `copy`, `add` (task), `delete`, lists `map/entry-lists` and `map/entry-lists/entries` | The entry file list that is picked in the view |
| `map/part-tokens/state`, `add`, `edit`, lists `map/part-tokens/lists` and `entries` | The part token lists, compared with the loaded map |
| `map/ai-threads/state`, `block`, `add`, `edit`, lists `map/ai-threads/missions` and `entries` | The AI threads of the picked mission |

## For other packages

- `ToolFiles` of `ed_map::session`: a service for files that are edited beside the maps. Saving all of the Map Editor writes them too, and
  closing the editor closes them.
- `ed_map::page::tell_all` tells every view of the maps that something changed.

## Different on purpose

- Edits can be undone, and saving the whole Map Editor writes these files as well. In C# each tool has only its own Save.
- "Revert" also drops the steps that made the changes.
- Only the entry file list that is picked is read. The search for a hash reads the others without keeping them.
- "Part Token Lists" has the lists of one file. With several such files C# shows them together, but no game has more than one.
- An ID, an index or a slot that is out of range is refused and stays in the field. C# clamps it.

## Tested

`tests/list_files.rs`: the bytes of load lists, part tokens and made AI threads against the C# code (`parity-app/Generators/MaptoolsListFiles.cs`),
and all commands on made-up projects. `list-files.test.ts` tests the page, `e2e/map-list-files.spec.ts` all four kinds from opening to saving.

## Left for others

- The auto invade points come from the `AIP` bank of Elden Ring only, as in C#.

## To check with real files

G90 in [what is to verify](../PROGRESS/to-verify.md).
