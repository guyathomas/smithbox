# Handover: sounds

Written on 2026-12-23 for an agent that knows nothing of the sessions before. The Sound Editor lists the sound banks of a game (FMOD in
the older games, Wwise in Elden Ring, Nightreign and Armored Core VI), plays and exports the sounds in them, and brings back
sounds of the game in the Wwise games.

## State

| Package | Where | State |
|---|---|---|
| script-sound-formats | `crates/sb-sound` | merged, pull request 11. Checked by other agents: `docs/formats/sound-check.md` |
| script-sound-backend | `crates/ed-sound/src/backend` | checked by two other agents, in pull request 38 |
| script-sound-ui | `crates/ed-sound`, `ui/src/editors/sound` | not started, the next one |

There is no unfinished branch. The program shows nothing of the Sound Editor yet, but the commands of the backend are
registered, and a field with the number of a sound (in params, for example) already gets links to it.

Read `docs/formats/sound-backend.md` first: what was ported, what the page needs, what is different on purpose, the known gaps and
what is needed to ship it. `docs/formats/sound-backend-check.md` has what the checks found and which tests are missing.

## Next step

script-sound-ui: `GUI/`, `Framework/` and `Tools/` in `src/Smithbox.Program/Editors/Sound Editor/`, 2,483 lines (the row in
`docs/map-script-2.md`). `ed-param` is the example for the page and its lists.

- The commands are in `backend/commands.rs`, and their types in `ui/src/bindings/ed-sound/backend.ts`. The lists aren't there: make
  them in `ed-sound` from the part `Sounds` (`files().banks`, `state`, `loaded`, `format_of`, `sound_status`, `bank_status`).
- The links `sound/event/..`, `sound/find/..` and `sound/select/..` have to be taken by the page. `sound-backend.md` has their form.
- The small Play/Stop button that C# draws beside a field with a sound isn't there yet. Its backend is the task `sound/play-number`
  with `{ number, soundType? }`. A `sound/stop` ends it once the task has begun. One that is sent in the same moment as the task
  comes too early, and the sound plays, so the button should also cancel the task. It belongs to the shared fields (`docs/handover/references.md`), not to the Sound Editor.

## What other packages have to know

- **core-updater-release:** without `vgmstream-cli.exe` (r2168, ISC licence) nothing plays, and only wem files can be exported. It
  isn't in the repository, because the root `.gitignore` has `*.exe`. The folders `vgmstream`, `Assets/SOUND` and `Assets/TAE` aren't
  in the package that `tauri.yml` makes. On Linux the program needs libasound2.
- **script-tae-effects-combo, script-cutscene-viewport:** there is one player for a project, and a new sound ends the one before.
  Playing several at once at given times isn't there. The `Decoder` and `AudioOutput` in `ed_sound::backend` can be used for that.
- **core-mcp-tools-data:** `sound/search` and `sound/find` are tasks. The first one reads files for some seconds.

## Traps

- cpal's stream waits for its thread when it is dropped, and that thread may be waiting for the player's lock. Never close the
  device while the lock is held: the whole project hangs then. That happened, and only a device that waits like cpal's shows it
  (`a_device_that_waits_when_it_is_closed`). The silent device doesn't.
- Only the crate `app` turns on the feature `audio`, and `ci/check.sh` leaves `app` out for Windows and macOS. After a change in
  `output.rs`, run clippy for `ed-sound` with `--features audio` for both, with the variables that `check.sh` sets.
- The reference data comes from the C# classes: `parity-app/Generators/ScriptSoundBackend.cs`. A LINQ `Select` in it needs
  `ToArray()`, or it shows the state after the save.
- A test that writes a script and starts it can fail with "Text file busy" when another test starts a program at that moment. The
  tests of the decoder run one at a time for that reason.

## Programs of the checks

On the branch `claude/handover-check-tools`, in `sound`. Their paths (`/home/user/check-ed-a`, `/home/user/check-ed-b`,
`/tmp/...`) are those of a machine that is gone and have to be changed.

- `against-csharp`: a generator of random projects in C# and the comparison with Rust.
- `playing-and-saving`: an ALSA device without a sound card, to run the real cpal on a machine without audio; stress tests;
  faults to put in on purpose.

## Not verified

No real game file was tried and no sound was heard. For the maintainer, all of it once there is a page:

- G13 and G14 in `PROGRESS.md`: banks of each game list the same as in the C# program, and a sound that was brought back plays in
  the game.
- Windows: a sound plays, pauses, seeks, loops and stops, also after the headphones were unplugged. Needs `vgmstream-cli.exe` in the
  folder `vgmstream` beside the program.
- Real game files: sounds of each game play and export (FMOD: Dark Souls to Sekiro, Wwise: Elden Ring and later), and sound the same as in
  the C# program.
