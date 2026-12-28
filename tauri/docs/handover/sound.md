# Handover: sounds

Written on 2026-12-23 for an agent that knows nothing of the sessions before. The Sound Editor lists the sound banks of a game (FMOD in
the older games, Wwise in Elden Ring, Nightreign and Armored Core VI), plays and exports the sounds in them, and brings back
sounds of the game in the Wwise games.

## State

| Package | Where | State |
|---|---|---|
| script-sound-formats | `crates/sb-sound` | merged, pull request 11. Checked by other agents: `docs/formats/sound-check.md` |
| script-sound-backend | `crates/ed-sound/src/backend` | checked by two other agents, in pull request 38 |
| script-sound-ui | `crates/ed-sound/src/ui`, `ui/src/editors/sound` | in pull request 115: [script-sound-ui](../packages/script-sound-ui.md) |

There is no unfinished branch. The Sound Editor has its page, and a field with the number of a sound (in params, for example) gets
links to it.

Read `docs/formats/sound-backend.md` first: what was ported, what is different on purpose, the known gaps and
what is needed to ship it. `docs/formats/sound-backend-check.md` has what the checks found and which tests are missing.

## Next step

The small Play/Stop button that C# draws beside a field with a sound isn't there yet. Its backend is the task `sound/play-number` with
`{ number, soundType? }`. A `sound/stop` ends it once the task has begun. One that is sent in the same moment as the task comes too
early, and the sound plays, so the button should also cancel the task. It belongs to the shared fields
(`docs/handover/references.md`), not to the Sound Editor.

## What other packages have to know

- [Portable builds](../packages/core-updater-release.md) include `Assets/SOUND`, `Assets/TAE` and the r2168 decoder
  under `vgmstream` beside the program. The build fetches the Windows and Linux decoder archives and builds the
  Apple silicon decoder from pinned sources. For a local development build, supply `vgmstream-cli.exe` and its DLLs
  on Windows or `vgmstream-cli` on Linux and macOS. Without the decoder, playback and decoded exports are unavailable.
  Raw WEM export still works. Linux also needs libasound2.
- The Time Act and Cutscene viewports create independent players with `ed_sound::backend::Player::voice`.
  They share the decoder and output. Time Act plays up to eight overlapping event sounds. Cutscenes can play
  twelve plus a separate subtitle voice. See [cutscene playback](../packages/script-cutscene-viewport.md).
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

No real game file was tried and no sound was heard. For the maintainer, with the page:

- G13 and G14 in `PROGRESS.md`: banks of each game list the same as in the C# program, and a sound that was brought back plays in
  the game.
- Windows: a sound plays, pauses, seeks, loops and stops, also after the headphones were unplugged. Needs `vgmstream-cli.exe` in the
  folder `vgmstream` beside the program.
- Real game files: sounds of each game play and export (FMOD: Dark Souls to Sekiro, Wwise: Elden Ring and later), and sound the same as in
  the C# program.
