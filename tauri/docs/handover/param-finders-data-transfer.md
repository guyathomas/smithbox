# Handover: param finders, comparison, CSV and row names

For an agent that knows nothing of the earlier sessions. State of 2026-12-23. Read `tauri/docs/HANDOVER.md` first.

## Done

Two packages of the Param Editor, both in [PR 61](https://github.com/guyathomas/smithbox/pull/61), branch `claude/project-thread-ygmxjg`. Each was compared with the C#
by a second agent, and all 21 findings are answered (20 with a fix, one is on purpose). `PROGRESS.md` says whether the PR is merged.

| Package | Rust, in `crates/ed-param/src` | Page, in `ui/src/editors/param` | Tests |
|---|---|---|---|
| `param-finders-compare` | `finders_compare/` | `finders_compare/` | `tests/finders_compare.rs`, `finders.test.ts`, `e2e/param-finders-compare.spec.ts` |
| `param-data-transfer` | `data_transfer/` | `data_transfer/` | `tests/data_transfer.rs`, `transfer.test.ts`, `e2e/param-data-transfer.spec.ts` |

- **Finders and comparison**: the tool "Search" with six finders, the Modified Filter with its colours in the lists, params of other
  projects, the comparison report.
- **Data transfer**: CSV export and import (window, file, folder), import and export of row names, name edits for the selected rows.

What each does differently from the C#, and why, is at the top of its `mod.rs`. Read that before you "fix" a difference.

Changed in other packages: `modifiedfilter` in `search_engine/rows.rs`; the CSV links in `edit_core/navigate.rs`; colours and menu entries in
`ui_shell_lists`; `lib/shell/TopBar.svelte`, where menus with the same label become one, so any package can add to Tools.

## Not done

Nothing is half written and there is no unfinished branch. These parts are missing, in the order I would do them:

1. **Names from referenced rows and texts** (Inherit and Proliferate, `ParamRowNameManipulationTool.cs`). The command is there:
   `param/references/take-names {view, field, from, append}` in `references/names.rs`. What is missing is the page: `NamesEdit.svelte`, `NamesDialog.svelte` and
   `rowMenu.ts` in `data_transfer/` only offer names from aliases (`param/names/from-alias`). The command has a source for aliases too, so then
   decide which of the two stays.
2. **`modifiedfilter` in a mass edit** fails with a message. A `SearchContext` (`search_engine/context.rs`) doesn't have the filter; `RowSearch::run`
   passes the project on instead.
3. **The question on first opening a project** whether to import row names (`ImportRowNamesPrompt` in `ParamEditorScreen.cs`) is asked nowhere.
   `param/names/import` with the program's own names and no param does what a "yes" needs. The project file has the field
   `imported_param_row_names`.
4. **A click on a finder's result** goes to the param and row, as in C#, but doesn't scroll to the field. `param/find/go` returns the path of the
   field; `ui_fields/FieldList.svelte` would have to reveal it.
5. **"Name Manipulation > Set Target Field"** in the menu of a field (`ui_fields/menus.ts`). The field is chosen on the page instead.
6. **A menu that builds the selectors** of the Modified Filter's rules. It belongs to `param-ui-mass-edit`; until then they are typed.
7. "Generate" on the Row Names page: done, see [its page](../packages/param-row-name-generator.md).

Small things seen and left: the tabs of a narrow Tools panel are cut off without a hint (`lib/kit`); a param selector in a rule that no param
matches shows 0 rows without a hint; a search can be cancelled between two params, not within one.

## What other packages can use

- `ed_param::finders_compare::find_value`, or the task `param/find/value`: every field with a number, for event flags and the like.
- `param/filter/marks`: ask once for all rows and params on screen, not once for each row.
- `view-changed` with `Filter` goes to every open view when the filter's rules or the loaded other projects change.
- `data_transfer::{adjust, replace, names_from_alias}` for names, and `CsvImport`, which plans an import without the lock.

## Traps

- The finders' tool is called "Search" on screen, though its key is `PARAM_Tools_Header_Data_Finders`. A browser test looked for "Data Finders" and
  timed out, which looks like a problem with the focus.
- The Param Editor's first tool depends on which packages are there. Browser tests have to choose theirs in "The tool to show".
- A list inside a tool page needs `min-height: 0`, or every row is made and the program freezes. There is a test for it.
- Running a parity generator again changes `regulation.bin` in the fixtures of `ParamSearchEngine` each time. Don't commit that.
- The C# program for the generators takes minutes to build. Build it once and pass `-p:AppBinaries=<folder>`, as HANDOVER.md says. The generators
  here are `ParamFindersCompare` and `ParamDataTransfer`.
- A line in a CSV belongs to the n-th row with its ID. That is why an export of some rows also has earlier rows with the same ID.

## Never verified

No real game file, no Windows, no real Oodle library, and only Chromium, not WebView2. Speed was measured with made-up params only.
Lines for "To verify by the maintainer" in `PROGRESS.md`:

On Windows, with the program:

| What to try | Rests on it |
|---|---|
| Typing in a CSV of nearly 2 MB in the import window stays fluid. A longer export isn't shown, but can be copied and saved | `SHOWN_BYTES` in `data_transfer/state.svelte.ts` |
| A CSV saved by Excel as "CSV UTF-8" comes back without a change, except floats that Excel rounds. With a decimal comma in Windows, the import says that the delimiter seems to be `;` | CSV import |
| Exporting to a folder while Excel has one of the files open lists that file as left out and writes the others | export to folders |
| A comparison report pasted into Notepad has proper line breaks | the report |
| Rules of the Modified Filter made in the C# program give the same matches here, and the other way round | the shared rules file |

With real game files:

| What to try | Rests on it |
|---|---|
| Elden Ring, Tools > Search, field value 0 in all params: how long it takes, Cancel, scrolling the results | the search in one thread, the limit of 100,000 results |
| All params of a real mod exported to a folder and imported again: 0 cells affected, 0 rows added | every CSV import |
| Armored Core VI: the same for `ThrustersLocomotionParam_PC` | CSV of params with arrays and bit fields |
| A report against another project, also one with another regulation version | the report |
| The program's row names imported for all params of a project with names of its own, with and without "Replace Empty Names Only", then undone | row names |

The real Oodle library matters here only for opening and saving a project.
