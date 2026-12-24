# script-text-tools: search, replace, export, import, languages

`ed-text/src/tools` and `ui/src/editors/text/tools`: what works on more than the selected entries. C#: `GlobalTextSearch.cs`,
`GlobalTextReplacement.cs`, `FmgExporter.cs`, `FmgImporter.cs`, `TextImportPlan.cs`, `TextStoredExportList.cs`, `TextDataTransferTool.cs`,
`TextLanguageSyncTool.cs`, `TextCoverageReport.cs` and `FmgDumper.cs`. The files have the format of the C# program.

## Where

- `mod.rs`: what the tools share: names for rows, and `change`, which makes new entries and changed texts one step of undo.
- `search`, `replace`: the results of each view stay in the project, with a number for each run. The patterns are those of .NET, from
  `sb_core::pattern`, which came from the param search.
- `export`, `stored_files`, `import`: writing a file, the list of files, and what one of them would do. `sync`, `coverage`, `dump`.
- The page: `panels.ts` registers the five tools, `menus.ts` has the menus of the lists and the menu Tools, `actions.ts` what they start,
  `state.svelte.ts` what was written in the tools of a view.

## Commands and lists

| Name | What it is |
|---|---|
| `text/search/{run,state,clear,copy}`, list `text/search` | The last search of a view. Cells: where, first line. Selecting shows the entry |
| `text/replace/{preview,state,include,clear,apply}`, list `text/replace` | The same for a replacement. More cells: the text, the new one, `1` when it is included |
| `text/export/{name,folder,run}` | The name that is made up; the folder; writing the file. `exists` says that there is one and nothing was written |
| `text/exports`, `text/exports/{rename,archive}` | The files in the folder of the project and the chosen one |
| `text/import/{load,plan,apply,clear}` | Reads a file or the clipboard for a view; what it would do now; doing it |
| `text/sync/{sources,run,from}`, `text/primary-language` | Where each container can take texts from; a language into others; one container into another |
| `text/coverage`, `text/dump` | What the other languages lack; all texts as files |

## Different on purpose

- An empty pattern is refused, where C# puts the replacement between all letters.
- The place of a result begins with its language when all languages are searched. Each entry is listed once.
- Containers that the list hides as unused are left out by the search too, so that every result can be shown.
- Apply is only possible while the fields say what the preview was made with. A pattern has as much time for a container in the preview,
  and for a file when it is applied, as for a param.
- An export asks before it replaces a file also in the tool, and its name has the language.
- An import is planned again when it is applied, for the texts as they are then. Of several entries with one ID the first counts.
- Language Sync doesn't count or change what is the same already, so a second run makes no step of undo.
- "All languages" ticks every target. The languages to sync from are in the menus also when they weren't read yet.
- The dump has a folder for each container. In C# those of the DLCs write over each other, and some containers are left out.

## Left to others

- Merge: [script-text-merge](script-text-merge.md).

## Tests

`cargo test -p ed-text --test tools`, `pnpm vitest run src/editors/text/tools` and `e2e/script-text-tools.spec.ts`, which searches, replaces,
exports, imports, compares, syncs and dumps. That exports read and look like those of C# is compared in script-text-core
(`stored.json`), the patterns in param-search-engine. The tools themselves weren't compared with the C# program.

## To check with real files

- An export of this program can be imported in the C# program, and the other way round.
- Elden Ring: a search in all languages, a replacement in a few hundred entries and Undo take a few seconds at most.
- Language Sync from English to all languages: the changed texts have the prefix, and the game starts in another language.
