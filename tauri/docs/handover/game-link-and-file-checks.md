# Handover: the link to the running game, and checking files the way the games read them

Written for someone who knows nothing of the earlier sessions. Paths are from `tauri/`.

## Done

| Package | Crate | Pull request | Its page |
|---|---|---|---|
| Groundwork for both (marks for automatic saves, components over every editor, data files in the Windows package) | several | 12 and 15, merged | `docs/architecture/` |
| core-game-link | `sb-process`, `ui/src/lib/game-link` | 47, all checks passed for 226b5ac7 | `docs/packages/core-game-link.md` |
| core-game-read-formats, core-game-read-havok | `sb-gameread`, `ui/src/editors/project/game_file_check` | 60, all checks passed for 3ded513c | `docs/packages/core-game-read.md` |

- Each package was ported by one agent and checked by another. All findings are fixed.
- Each page says what the package exports, what an editor has to do, how it differs from the C#, and what only Windows or real files can show.
- No code of this stream is unfinished or on a branch without a pull request.

## Not checked

- Nothing here has met a real game, a real game file or Windows. The game link ran against made-up processes on Linux and a small stand-in
  program under Wine. The readers give the same reports as the C# for about 2,260 cases made by hand and many thousand damaged files.
- If the Game File Check is wrong about a good file, it holds that file back when the user saves. Save Anyway writes it, and the setting "Check
  Saved Files for Game Problems" turns the check off. The first test with real files should be: save one file of each kind without a change.
- The search for gaps in the tests of the Havok readers stopped halfway ("What is left" in `core-game-read.md`). To go on, break
  one line at a time in `crates/sb-gameread/src/havok/hkx/`, run `GROUP=hkx cargo test -p sb-gameread --test readers`, and add a case where
  it still passes. A script did that; it is [break-lines.mjs](break-lines.mjs) beside this page. It is optional.

## Editor integration

The Param, Map, Time Act and Havok pages include the applicable shared game controls. The Game File Check used during saves is separate from the read-only checks below.

An editor that saves through `sb_edit::save` gets the file check without doing anything. One that writes a header and its data (`.bhd`/`.bdt`)
   has to use `write_pair`.

## File checks in the game tools

The Text, GPARAM, Material, FX and Texture editors have read-only file checks. The checks use the open
project and its game profile. They do not require a running game. The five live reload actions remain
unavailable. A successful check does not establish that the game has accepted an edit.

Each editor sends a task for the active view with a source selector. The result describes the snapshot
at the time of the request. Check again after editing or saving. Closing the panel cancels a pending
request. Individual errors, including an unavailable original, do not turn into a successful zero-byte
file. Empty results are separate from missing game profiles.

| Tool | Where to check | What to try |
|---|---|---|
| FMG | Text Editor | Select an FMG, then check its container, the original and modified text. Check the entry ID range. The modified search uses the primary language and the item and menu binders for DS3, ER, AC6 or Nightreign. |
| GPARAM | GPARAM Editor | Select a file, change a field and compare the serialization of the open file, the original and unsaved files. Profiles cover DS2, Scholar, DS3, Sekiro, ER, AC6 and Nightreign. |
| MATBIN | Material Editor | Check an ER, AC6 or Nightreign material. Error-level diagnostics must prevent a successful serialization. Compare the original and modified records. MTD files are outside this profile. |
| Effects | FX Editor | Inspect one loaded effect, compare its original and check all unsaved effects across the open binders. The profile covers DS3, Sekiro, ER, AC6 and Nightreign. |
| Scaleform movies | Texture Editor | Check a saved ER or AC6 movie, then edit it and repeat. The task reads the actual GFX file in the project and warns about newer unsaved changes. Check the saved list after saving twice to the same path. |

The shared result types live in `sb-core/src/game_files.rs`. The panels use `ui/src/lib/game-link/FileChecks.svelte`.
Each editor owns the selection, file lookup, format checks and serialization in its `file_checks.rs`.
The returned sizes describe the individual files before outer container compression.

### Remaining work

The C# versions of `script-text-reloader`, `script-gparam-reloader`, `visual-material-reloader`,
`visual-fx-reloader` and `visual-scaleform-reloader` also change a running Windows game. These packages
remain partial. The file checks leave game processes, files, undo history and dirty flags alone.

## Traps

- Work with the game only in a task and never while the project is locked: a search through its memory takes seconds.
- A save that the user didn't ask for has to run inside `sb_edit::automatic_save`, or the Game File Check window opens again and again.
- In a reader, look whether data is in the file before counting it as work (`GameFile::count`). The other way round, a damaged file is let
  through instead of held. That was the main mistake the second agent found.
- The test files of most reader groups are at their limit of 250 KB. For a new case, take out another or use fewer seeds.
- `ErrorCode::Held` is only for files that the check holds back. The shell leaves them out of its message about a failed save, because the window
  asks about them.

## For the maintainer to verify

| What to try | Rests on it |
|---|---|
| On Windows: `cargo test -p sb-process` passes | Noticing a deleted watched folder; all code that starts code in another process |
| In ER, NR, AC6, SDT and DS3 without EAC, once an editor shows the tools: Reload World, Quit Out (ER, NR), reload one character, several, and `c0000`. The full table is at the end of `docs/packages/core-game-link.md` | Every tool that changes the running game |
| Press Reload World at the title screen, close Smithbox at once, then load a save: the game neither quits nor loads by itself | Withdrawing requests when a project closes |
| With real game files, in each of the eight games of the check: save one file of each kind that `docs/packages/core-game-read.md` lists, without a change. The window stays closed, and the log doesn't say that a file couldn't be checked | Every save of every editor: a wrong rule holds good files back |
| In a DS3 project set "Param Save Compression" to "ZSTD [ER:SOTE]", change a param and save. The Game File Check window opens, and the file in the project stays as it was until Save Anyway. Don't Save leaves it alone. Set the compression back afterwards | Holding a file back, and the window |
| With "Check Saved Files for Game Problems" off, the same save goes through | The way out if a rule is wrong |
