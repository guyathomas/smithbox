# core-game-read-formats and core-game-read-havok

The Game File Check: every file is read the way the game's own code reads it, just before it is written. A file that the game would refuse or
crash on is held back until the user decides. The crate is `sb-gameread`, for ER, NR, AC6, SDT, DS3, DS1R and both versions of DS2. The files
of other games aren't checked. The C# is `Andre.Formats/GameRead` and `Project Editor/GameRead`.

- **The check:** `checker.rs` opens the compression and the archives, and `profile.rs` has the rules of each game. One reader for each format is in
  `formats/`, or in `havok/` for animations, navigation and cutscenes.
- **The guard:** `guard/` is a `ProjectExtension` that installs a hook with `ProjectFiles::before_checked_write`. It never locks the project there.
- **Commands `game-read/*`:** the query `saves`, the list `findings`, the edits `noticed` and `drop-held`, and the task `save-held`.
- **The window:** `ui/src/editors/project/game_file_check`. As in C# it only opens by itself.
- **The setting** is `Project_Check_Files_On_Save`, "Check Saved Files for Game Problems" in the preferences. It is on by default.
- **sb-edit and the shell:** a held file is a failed save with `ErrorCode::Held`. Its document counts as half written, so only another save makes it
  clean. `asksAboutHeld` in `$lib/shell` keeps held files out of the box about a failed save while the window asks about them.

## What it exports

```rust
let game = GameReadProfile::of(Game::Er);                     // None: nothing is known about how this game reads
check(game, name, data, split_data, &ReadOptions) -> Result<Vec<GameReadResult>, ReadError>    // an error says nothing about the game
GameReadResult { file, report }                               // file: "a.anibnd > b.hkx" inside archives, empty for the saved file itself
GameReadReport { issues, counts, broken, .. }                 // broken: something is fatal. 20 issues for each rule, counts has all
GameReadIssue { severity, rule, offset, message, .. }; GameReadSeverity::{Notice, Wrong, Fatal}
havok::anibnd_hkx::compendium_needed(hkx) -> Option<u64>      // the compendium that a Havok file takes its types from. For the Time Act editor
havok::anibnd_hkx::compendium_has(compendium, id) -> bool     // both take unpacked files
guard::Checker(Arc<CheckFile>)                                // a shared value: a test of a held save puts a check of its own there
```

What an editor has to do:

- **Nothing, if it saves through `sb_edit::save` and `ProjectFiles`.** Its files are checked, and a held one is in the report like any failed file.
- **Write a header and its data with `write_pair`.** With two calls the files inside a split archive aren't checked.
- **Wrap a save that the user didn't ask for in `sb_edit::automatic_save(|| ..)`.** It then opens the window only for new problems. The mark belongs
  to the thread: ask `is_automatic_save()` before starting another one, and wrap again in there.

## How to add a reader

1. Write a `GameFileReader` in a file in `formats/` or `havok/`. `name()` is the name of the C# class, and the line in `READERS` (`reader.rs`) goes
   where that name is in the alphabet, as C# runs the readers in this order. What differs between games goes into `GameReadProfile`.
2. Read through `GameFile`. A read outside the file ends the reader and becomes a fatal finding, so use `?` where the game doesn't look either, and
   `has` where it does. A rule that the game's own files break goes into `own_mistakes` of the profile, which makes a note of it.
3. The work is limited (`work.rs`): a reader may read about 4 million values, and 8 more for each byte of the file. Each read of `GameFile` counts by
   itself. Where you go through a `span` or `rest`, call `file.count(n)` first, but only after you know that the `n` values are in the file.
   Otherwise a damaged number ends the check where the game would crash. Count a message that can come up very often as `Work::MESSAGE`.
4. Compare it with C#: a generator `tauri/parity/Generators/GameRead*.cs` fills a `GameReadFixtures`. `Add` writes the whole report of a file made
   by hand, at least one for each rule, and `Fuzz` hashes the reports of many damaged files. `tests/readers.rs` fails for a reader without cases.
   - In `tauri`, `dotnet run --project parity -c Release-linux -p:Only=GameReadFlver -- GameReadFlver` writes the fixtures of one generator.
   - `GROUP=flver cargo test -p sb-gameread --test readers` compares one group. For a damaged file with another report it prints
     `GAMEREAD_SHOW=<group>:<entry>:<seed>`. With that in the environment the generator shows the C# report and writes no files.

## What differs from C#

The check:

- **It gives up on a file whose lists lead to the same data again and again**, where C# can take minutes or hours. If something fatal was found by
  then, the save is held. Otherwise the log says that the check failed and the save goes through.
- **What is fatal in one file of an archive counts even if the check doesn't work for another.** In C# such an archive is saved.
- **Findings of the same severity stay in the order in which they were found.** C# mixes them when there are more than 16.
- **A big-endian BND4 is held whatever number of files it has.** With 128 to 255 files, for example, the check fails in C#, so the archive is saved.
- **A model that says it has more nodes or face sets than it can hold is held.** In C# the check fails, so the model is saved.
- **Graphics settings:** an empty field that starts where another one does is never said to have more than 255 values.
- **Names with rare letters:** scenes of cutscenes are compared in lower case (C#: upper case), and `ſkeleton.hkx` counts as a skeleton.

The guard and the window:

- **There is one question about a file that is held when the user saves**, the window. C# shows a message box as well.
- **Save Anyway and Don't Save are only for the files that the window showed.** What was held since then stays held.
- **A held file that can't be written on Save Anyway stays held and the window asks again.** C# lists it as written, and the bytes are lost.
- **Save Anyway never replaces a newer file.** When the file was saved unchecked meanwhile, what was held is dropped. C# could write it later.
- **Approval applies to the revision shown in the window.** If another check holds the same path, review it again.
  For a normal save, Smithbox checks the original destinations again and saves any companion files together.
- **Approve Retry leaves the tool's files unsaved.** Repeat the action in its editor to apply the files and any edits
  to its documents together. Approval applies once to the same checked input and findings. For new files, the approval
  lasts until the group commits so that another held companion can be reviewed. A changed input needs a new review.
- **After an undo, a document with a held file still counts as unsaved until it is saved**, also after Don't Save.
- **Save Anyway also makes the timestamped backups**, if they are turned on.
- **The place and the size of the window last until the program ends.** It is resized at the right edge, the lower edge and the corner between them.

## What is left

Both packages are complete: all 24 readers of the C# are here, and nothing in the code waits for more. Two things could still be done:

- **The tests of the Havok readers were only partly searched for gaps.** Lines were broken on purpose to see whether a test notices. That was done for
  all other readers, and here for `hkx/curves.rs` and the first 300 lines of `hkx/walk.rs`. The rest of `walk.rs`, `packfile.rs`, `tagfile.rs` and
  `hkx/mod.rs` had only chosen lines broken, all of which were noticed.
- **The test files of most groups are full:** each takes just under 250 KB. A new case needs room, for example fewer seeds in `Fuzz`. In
  `cutscene.rs`, `navmesh.rs`, `old_navmesh.rs` and `anibnd_tae.rs` some lines are only covered by those damaged files, so fewer seeds can lose them.

## What only real game files can show

The readers were compared with the C# ones, but not with an installed game. For each game, save one of each of these files without a change, or
with a harmless one. The window must stay closed, and the log must not say that a file couldn't be checked. Notes are fine: the log counts them.

- All eight: `.msb`, `.fmg`, the regulation or the params, `.flver` (`.flv` in DS2), `.tpf`, `.esd`, `.ffxbnd`.
- All but DS2: `.emevd`, `.tae`, `.chrbnd`, `.anibnd`, and `.cutscenebnd` (`.remobnd` in DS3 and DS1R).
- All but DS1R: `.gparam` (`.fltparam` in DS2) and `.btl`. DS3 and DS2 also have `.btab` and `.btpb`.
- Materials: `.matbin` in ER, NR and AC6, `.mtd` in the others.
- Navigation: `.nva` in ER, NR, AC6, SDT and DS3, `.nvc` in ER, NR and AC6, `.nvva` in AC6, `.nvm`, `.mcg` and `.mcp` in DS1R, `.ngp` in DS2.

To exercise the window, run `pnpm e2e core-game-read-formats` in `tauri/ui`. This test gives a disposable Dark Souls III project
the C# sample regulation repacked with ZSTD (`ed-param/tests/fixtures/game_read/ds3-zstd.dcx`). Default preserves the input codec,
so the game file check holds the edited regulation until Save Anyway. Don't Save leaves the edit pending.

Choosing ZSTD in another game and switching to Dark Souls III keeps the shared preference. Smithbox ignores that override
for Dark Souls III and preserves the compression of each file.
