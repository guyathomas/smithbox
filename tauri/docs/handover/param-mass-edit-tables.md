# Handover: param mass edit and table groups

For an agent that knows nothing of the earlier sessions. State of 2026-12-23. Read `tauri/docs/HANDOVER.md` first. `PROGRESS.md`
says what is merged.

## Done

| Package | Rust, in `crates/ed-param/src` | Page, in `ui/src/editors/param` | Tests |
|---|---|---|---|
| `param-mass-edit-engine`, the mass edit language | `mass_edit_engine/` | none | `tests/param_mass_edit_engine.rs` |
| `param-ui-tables`, the groups of table params | `ui_tables/` | `ui_tables/` | `tests/ui_tables.rs`, `tables.test.ts`, `e2e/param-ui-tables.spec.ts` |

Both are in [PR 66](https://github.com/guyathomas/smithbox/pull/66). Each was compared with the C# by a second agent, and all 19 findings are
answered. What each does differently from the C#, and why, is at the top of its `mod.rs`. Read that before you "fix" a difference.

- **Engine**: commands `param/mass-edit/{apply,preview,help}`; in Rust `apply`, `preview`, `operate`, `check_field`, `help` and `Template`. A script is one
  step of the history. A script that fails takes everything back and answers with a result, not an error.
- **Tables**: the panel `param/tables`. The group that a view shows is that of its active row. The names of the groups are documents of their
  own, saved together with the params.

## The window: `param-ui-mass-edit`

@@WINDOW@@

## What other packages have to know

- `ParamViews::deselect` takes what `DocEdit::remove` returned, no longer row ids. For rows of which you only have ids and IDs there is
  `deselect_ids`. A view keeps the ID of a removed active row (`ParamView::removed_id`), so that its group stays shown.
- The cells of a row in the list `param/rows`: ID, name, compared value; then, only in a group with weights, chance and its explanation;
  then the game's text. On the page, `gameText(row, panel)` in `ui_shell_lists/menus.ts` knows where that text is.
- `ui_tables/panels.ts` removes and defines `param/rows` again, because panels of one side stand in the order they are defined, and Tables
  belongs between Params and Rows. Whoever changes the place or size of `param/rows` has to do it there.
- `mass_edit_engine::operate` gives a value of the field's type, but doesn't know how many bits the field has. Ask `check_field` before writing it.
- The MCP server can use `apply` and `preview` as they are: the engine holds no state of the interface.

## Not there

- The searches `fmg` and `modifiedfilter` inside a mass edit. The first finds nothing and gives a warning. For the second, `param-finders-data-transfer.md`
  says what a `SearchContext` lacks.
- The button that writes the group names into the C# source, for developers (`ParamDebugTools.DisplayQuickTableNameExport`).
- Widths of columns that the user sets, as in the other lists.

## Traps

- **Fixtures of `ed-param` are at 1.92 MB of 2 MB** with PR 66 alone. Big JSON files are packed as `.json.gz`: `Packed` in
  `parity-app/Generators/ParamUiTables.cs` writes them, `fixture` in `tests/ui_tables.rs` reads them. The largest that aren't packed are `edit_core/actions.json` (395 KB),
  `param_search_engine/searches.json` (244 KB) and `param_assets/meta_cases.json` (237 KB).
- An argument of `replacex` that starts with `$` is read as a variable, as in the C#. It needs quotes: `replacex (a):"$1x"`.
- A `##` hides only its own line. In the C# it went on to the next `;` and could swallow the command below. The scripts that come with
  Smithbox have such lines, so more of their commands run here than in the C#.
- Two `vitest` runs on one machine collide on port 23315. Give one of them `--api.port=<number>`.
- `loading_again_starts_over` in `crates/ed-tae/tests/tae_data.rs` failed once in seven runs, on a busy machine: each source was there twice. It
  looks like a race between two loads of a project. Nobody has looked into it.

## Never verified

Nothing ran with a real game file, on Windows, or beside the running C# program. For "To verify by the maintainer":

- Nightreign, `ItemTableParam`: Tables lists the groups, Rows shows only the chosen one, and its chances add up to about 100%. *Rests on it: param tables.*
- Rename a group (Alt+click), save, and compare `.smithbox/Project/Param Table Names/English/ItemTableParam.json` with one written by the C# program. Rename one and
  close without saving: the program asks. *Rests on it: saving of group names.*
- Search and scroll in the biggest table params at a good speed. *Rests on it: param tables.*
@@VERIFY@@
