# Handover: param finders, comparison, CSV and row names

For an agent that knows nothing of the earlier sessions. State of 2026-12-27. Read `tauri/docs/HANDOVER.md` first.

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

## Local follow-up

1. The row menu, Names page and edit dialog offer both directions of a row reference, field and row text,
   and aliases. The dialog uses the same captured rows to find matching fields and to apply a change, even
   after a link switches tables. A field's context menu sets the target field.
2. Mass edits have the list's `modifiedfilter` and `fmg` searches. A filter rule cannot use its own result,
   including through a semijoin or negation. The rule's two selector menus reuse Mass Edit's autofill.
3. A non-blocking prompt in the Param list offers row names when the configured language is available.
   Skip or a successful import records the answer on the project. Failed imports can be retried.
4. Picking a field value in the finder opens its row and reveals the field, expanding its containing group
   and clearing only a search that hides it. A field-name result without a row selects the param.
5. One undo rolls back both the row ID and name. A delayed field or row filter is scoped to its original
   document. A stale request from a previous param leaves the new one unchanged.
6. [Generate](../packages/param-row-name-generator.md) is available on the Row Names page.
7. The field menu loads information on demand. A name shows its alias and description, a value its type
   and range. A real field called ID or Name has its own path but still copies the unsuffixed name.
8. Wrapped row names use measured heights. The list tracks the extra height of visible rows so selection,
   dragging and scrolling use the same positions. Compact mode, table borders, help icons and the vanilla
   highlight switch work on the corresponding lists and fields.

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
