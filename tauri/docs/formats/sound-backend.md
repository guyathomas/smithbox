# Port: the backend of the Sound Editor (script-sound-backend)

What the agent that wrote it reported. The crate is `ed-sound`, module `backend`. The C# is `Data/`, `Actions/` and `Playback/` in
`src/Smithbox.Program/Editors/Sound Editor`, and `SoundReferenceHelper.cs`.

## Ported

| C# | Rust |
|---|---|
| `SoundData` | `files.rs`: which banks and streamed sounds a project has, where its own copies are |
| `SoundContainer` | `bank.rs`: what is in a bank; `mod.rs`: `Sounds`, the part of the project, and `load_bank` |
| `SoundFevCatalog` | `event_projects.rs` |
| `SoundIndex` | `index.rs` |
| `SoundMediaMap` | `media_map.rs` |
| `SoundNames` | `names.rs`. Naming a sound is `save_alias` of `ed-project` |
| `SoundEdits`, `ReplaceSoundAction`, `SoundImport.Vanilla` | `edits.rs` |
| `SoundExport` | `export.rs` |
| `SoundPlayer` | `player.rs` |
| `SoundOutput` (SDL) | `output.rs`, with cpal and a converter for the rate and the channels |
| `VgmstreamCli`, `SoundSource`, `WavHeader` | `decode.rs` |
| `SoundReferenceHelper` | `links.rs` (a `Resolver`), and the task `sound/play-number` for its button |

`parity-app/Generators/ScriptSoundBackend.cs` makes a small project for each of ten games. The tests compare with it
the lists of banks (for every game, from the real file lists), what is in the banks, their colours, searches, names of exported
files, and the files that a save writes, byte for byte.

## For script-sound-ui

- Links: `sound/event/<path of the bank with | for />/<event>[/play]`, `sound/find/<text>`, `sound/select/<path>[/<sound>]`. A
  resolver and `FoundSound.link` make the first one, and nothing takes them yet.
- `sound/overview` has the three documents to follow: the list of banks, the replaced sounds, the player. What a bank has
  follows the document with the bank's id.
- The player tells when it begins, ends or fails, not where it is. The page counts on by itself from `position`.
- `Sounds` has everything for the lists: `files().banks`, `state`, `loaded`, `format_of`, `sound_status`, `bank_status`,
  `is_edited`.

## Not ported

- **Item:** `SoundImport` but `Vanilla`, and `WemWriter` **Reason:** replacing a sound by one's own is switched off in C#.

## Different on purpose

- A bank of an `sd` archive that was saved is in the project's folder `sd`. C# lists it a second time after a restart, as
  `/sd/<name>`. Here there is one, and the project's copy is what it has. Matches of a search are not doubled either.
- When the list of events can't be read, a field with a sound says so. C# tries again with every frame that shows one. Here a
  search tries again.
- An event project in a binder that can't be read is left out alone. In C# those after it are missing, too.
- The length of a sound that plays comes from the header that the decoder writes first.
- A sound in Elden Ring that is in a bank twice under one number is the first one, as in the rest of the program.
- An export makes names that Windows allows on every system, and writes a WAV file under another name until it is complete.
- After a save the steps before it are gone, since undoing one would bring back what the file no longer has.
- If the audio device disappears, the sound goes on with the system's next one, three times at most.
- If the game's copy of a bank can't be read, its sounds have no colour. In C# all of them are "added".

## Needed to ship it (core-updater-release)

- `vgmstream-cli.exe` (r2168, ISC licence, whose text is in `src/Smithbox.Data/Licenses/vgmstream`) in the folder `vgmstream`
  beside the program, with the DLLs in `src/Smithbox.Data/vgmstream`. **The program itself isn't in the repository**, because the root
  `.gitignore` has `*.exe`. Without it everything works but playing and exporting as WAV, and the overview says why.
- `Assets/SOUND` (names of Wwise sounds) and `Assets/TAE` (letters of the types of sounds) in the package. `tauri.yml` copies
  neither yet, and not `vgmstream`.
- On Linux and macOS a build of vgmstream for that system, as `vgmstream/vgmstream-cli`. libasound2 on Linux.

## Not verified

- No sound was heard: the machine has no audio device. The code for Windows and macOS is only type-checked.
- The real `vgmstream-cli` r2168 for Linux decodes a small FSB5 file right: `cargo test -p ed-sound -- --ignored`, with its path in
  `VGMSTREAM_CLI`. The Windows program and real sounds were not tried.
- No real game file. `check.sh` leaves out `app`, the only crate with the feature `audio`, for Windows and macOS. To check it
  there: `cargo clippy -p ed-sound --features audio --target <target>`, as `check.sh` sets it up.
