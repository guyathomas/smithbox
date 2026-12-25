# script-sound-ui: the Sound Editor

`ed-sound/src/ui` and `ui/src/editors/sound`: the banks of the game, the sounds and events of a bank, the player, the properties
with the alias, exports, and the search over every bank. C#: `SoundEditorScreen.cs`, `Framework/SoundViewHandler.cs`, `GUI/` and
`Tools/SoundSearchTool.cs`. What reads, plays, exports and saves is in `ed-sound/src/backend` ([backend](../formats/sound-backend.md)).

## Where

- `views`: what each view shows, searches and has folded, and links that wait for their bank. `panels`: what the page asks for beside
  the lists. `lists`: the three lists; their cells are described there. `properties`: the lines about the bank, the sound or the event.
- The page: `SoundList.svelte` has the tabs with `Entries` and `Events`. `Player.svelte` also shows the running export and the
  replaced sounds that aren't saved. `shared.svelte.ts` keeps what a project has once: the export, the search, the last link.

## Commands and lists

| Name | What it is |
|---|---|
| `sound/banks`, `sound/sounds`, `sound/events` | Lists, each with the view as its argument |
| `sound/views`, `sound/view`, `sound/view/{open,close,activate}` | The views, and what one shows |
| `sound/view/read` | Task: reads the bank that is shown, and follows a link that waited for it |
| `sound/view/info` | Task: asks the decoder about the sound that Play would play, once |
| `sound/view/{search,tab,play-only,fold,go}`, `sound/view/listed` | Changes of a view; the sounds that a search leaves |
| `sound/properties` | The lines, the links between sounds and events, the alias |
| `sound/files/status-version` | Goes up when a bank was compared with the game's |

Links: `sound/select/<bank>[/<number>]`, `sound/event/<bank>/<event>[/play]`, `sound/find/<text>`.

## Different on purpose

- An alias applies when its field is left, so there is no Set button.
- The search asks once the typing pauses, and one that a newer text replaces is cancelled.
- A bank that couldn't be read has a button to try again.
- A list also finds a sound by its media ID and an event by its ID.
- An export that was cancelled says so without numbers. They are in the log.
- "Replace with WAV / .wem" is switched off in C# and isn't here.
- Without vgmstream the player says why nothing can be heard. C# has it in the log only.

## Left to others

The small Play button beside a field with a sound, in the shared fields ([references](../handover/references.md)). Its backend is the
task `sound/play-number`.

## Tests

`cargo test -p ed-sound --test ui`, `pnpm vitest run src/editors/sound` and `e2e/script-sound-ui.spec.ts`, which goes from opening a
project to a saved bank with `tests/fixtures/ui_project`. The files in it are those that the backend was compared with C# on.
Nothing was heard, and nothing was compared with the running C# program.

## To check with real files

- Banks, sounds, events and aliases of an installed game are as in the C# program, one FMOD game and one Wwise game.
- With `vgmstream-cli.exe` in the folder `vgmstream`: Enter and a double click play, Space pauses, the position runs with the sound,
  dragging it seeks, Loop and Volume work, and "Play on Select" follows the arrow keys.
- A bank exported as WAV and as wem, one export cancelled.
- A sound of a mod brought back to the game's own, undone, done again and saved. The game plays it.
- The first search over all banks: how long it takes, and that the window stays usable.
