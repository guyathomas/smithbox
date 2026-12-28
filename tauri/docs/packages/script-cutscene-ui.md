# script-cutscene-ui: the Cutscene Editor

`ed-cutscene/src/ui` and `ui/src/editors/cutscene`: the cutscenes and their cuts, the timeline with playback, the properties, camera
keys, the placement of a cut, and its actors. C#: `Editors/Cutscene Editor/{Framework,GUI,Tools,Data}`. What reads, changes and
saves cutscenes is in `ed-cutscene/src/core` ([script-cutscene-core](script-cutscene-core.md)).

## Where

- `views`: what each view shows and has selected, and links. `scene`: what the Havok files and maps say of a cut, kept by the file
  that it is from. `lists`, `timeline`, `overview`: what the panels show.
- `names`, `length`, `camera`, `placement`, `actors`, `new_actor`: what the menus, dialogs and tools do.
- `talk`, `gparam`, `links`: what the parameters of an event name (a subtitle with its voice, a GPARAM ID, a param row).
- The page: `shared.svelte.ts` has what a view shares (`useCutscenes`), `player.svelte.ts` the clock. `tools/form.svelte.ts` is what
  was typed in "Add Actor", and `tools/objects.svelte.ts` the characters of the map.

## Commands and lists

| Name | What it is |
|---|---|
| `cutscene/files`, `cutscene/cuts` | Lists, with the view as their argument |
| `cutscene/views`, `cutscene/view`, `cutscene/view/{open,close,activate}` | The views, and what one shows |
| `cutscene/view/read` | Task: reads the cutscene, its Havok files and the map. Again when `needsRead` says so, as after a new actor |
| `cutscene/view/{search,map,select-*,deselect,log}` | Changes of a view |
| `cutscene/name/*`, `cutscene/files/*`, `cutscene/cuts/*`, `cutscene/starters` | New, copy, paste, rename and delete |
| `cutscene/length/{preview,change}` | Change Length |
| `cutscene/timeline`, `cutscene/timeline/{pick,drag}`, `cutscene/event*`, `cutscene/templates*` | The timeline and its events |
| `cutscene/overview` | What a cut has, while nothing is selected |
| `cutscene/camera*` | The mode and the keys of a camera, and clips recorded in the Map Editor |
| `cutscene/placement*`, `cutscene/maps`, `cutscene/map/objects` | Moving a cut, and what stands in the map |
| `cutscene/actors*`, `cutscene/characters`, `cutscene/character/read`, `cutscene/param-rows` | The actors |
| `cutscene/viewport/{open,sync,finish}` | Open a view, update its scene and finish a pending gizmo edit |
| `cutscene/viewport/{pose,overlay,choose}` | Move playback, read the displayed frame and change preview choices or camera keys |

Properties are the sources of `ui/props`. An edit there is a step of the view's history, through `bank::prepare`.

## Different on purpose

- A name, a number and a text apply when their field is left. Dialogs with several fields apply with their button.
- An animation is a list to search in "Add Actor", as are the character and the param row.

## Viewport

See [script-cutscene-viewport](script-cutscene-viewport.md) for actor animation, the map, camera keys, gizmos, effects, audio and playback.

## Tests

`cargo test -p ed-cutscene`, `pnpm vitest run src/editors/cutscene`, and `e2e/script-cutscene-ui.spec.ts`, which goes from opening a
project over playback, camera keys, a subtitle, a placement and a new actor to the saved file, with `tests/fixtures/ui_project`. The
made-up cutscene in it has clips that the Game File Check rightly refuses, so the test saves with "Save Anyway".

Nothing was compared with the running C# program, and no cutscene of a real game was opened.

## To check with real files

- The cutscenes, cuts, events, actors and maps of an installed game are as in the C# program, one with `cutscenebnd` and one with
  `remobnd`.
- Playback runs at the speed of the game, goes on with the next cut, and loops.
- For [W32](../PROGRESS/to-verify.md), save changes to length, new actors of all three kinds and camera keys. Check playback in the game.
- A cut moved with "Cut Placement" to where the player stands is there in the game.
- The first "Add Event" reads every cutscene for its templates: how long it takes.
