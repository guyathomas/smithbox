# havok-anim-session: the backend of the Animation Editor

Crate `ed-animation`: the open character with its clips, edits as steps, the work files, export into the anibnds, what time acts and behaviors say
about a clip, and characters of other projects and games to take clips from. The edits themselves are in `sb-clip`. The page is `havok-anim-editor-ui`. C#:
`Editors/Animation Editor/Data/`.

## Where

- `bank`: `AnimationBank`, a part of the project with one open character at most. `OpenCharacter` has the clips, their work, and which of it is saved
  and exported. `AnimationCharacter` is what the files have, and never changes.
- `work`: the files in `.smithbox/Animations/<set>/`. `Work.json` lists the clips, `<clip>.base.bin` has the frames, `<clip>.keys.json` the keys. The C#
  program reads and writes the same ones.
- `checks`: `TimeActs`, `GravityCheck`, `behavior_clips`.
- `retarget`: `RetargetSources`, a part of the project; `Preset`.
- `names`: `a000_003000` and `a00_3000`.

## Commands

| Command | What it does |
|---|---|
| `animation/characters` | The characters with an anibnd |
| `animation/assets/scan`, `animation/assets` | Task that looks through all containers of objects; those found so far |
| `animation/open` | Task: opens a character or object. `Conflict` when the open one has unsaved work and `discard` is false |
| `animation/state`, `animation/clips` | What is open; its clips |
| `animation/export` | Task: saves the work and writes the anibnds |
| `animation/clip/{select, delete, revert}` | Edits. The last two are steps |
| `animation/clip/{free-name, name-problem}` | A name for a new clip; what is wrong with a typed one |
| `animation/clip/{duplicate, rename}` | Tasks, one step each |
| `animation/clip/info` | Task: frames, length, tracks, number of keys |
| `animation/clip/events`, `animation/clip/gravity` | The events of its time act; task that says whether gravity is off while it rises |
| `animation/time-acts/refresh` | Task: reads the time acts again, after the TimeAct Editor saved |
| `animation/retarget/{sources, open, character}` | Tasks: projects and games to take clips from; opens one; its clips |
| `animation/retarget/{preset, preset/save}` | Tasks: what was set for a pair of skeletons |

The link `animation/open/<character>/<clip>` selects a clip, by its name or animation ID. For another character it sets `wanted` in `animation/state`: the
page asks about unsaved work and calls `animation/open`.

## For the interface and other packages

- `clip(cx, id)` gives the clip as it plays, and `compared_clip` the one of the anibnd or the game. Both read files, so call them in a task and not with
  the project locked.
- `edit_clip` and `edit_clips` make a step of the result of an operation in `sb-clip`. `live_clip` shows a version while something is dragged; the next
  step or `live/cancel` takes it back.
- `add_clip` takes any content, such as a retargeted or imported clip.
- A clip is an `Arc<EditableClip>`. Whether something is unsaved goes by which one it is, so an undo to the saved version is saved again.
- Ids of clips stay when the character is opened again.
- **Save** writes only the work files. **Export** writes the anibnds, and all else in them keeps its bytes. It makes backups as every save does.
- An export opens the character again, so the history of steps ends there.
- `AnimationMeshSource` of C# is in [havok-anim-fbx](havok-anim-fbx.md), with the interchange of models.

## Different on purpose

- With a damaged `Work.json` the character isn't opened, and the message says why. C# opens it without the work, and the next save writes over it.
- The files of a clip without work go to the project's backups. C# deletes them.
- A work entry that can't be read is kept until there is new work on that clip.
- After a save that failed halfway, the next one writes all work files again.
- A time act that can't be read doesn't hide the others of its binder.
- DS1R uses the definitions of events of DS1.

## Compared with C#

Generator: `parity-app/Generators/HavokAnimSession.cs`. Characters of DES, DS1R, DS3, SDT and ER and an object of DS3, made up, with time acts and
behaviors: what is opened, a clip with keys on three layers, two new clips, a deleted one, names, gravity, the work files, the exported anibnds
with a hash of each file, and what is opened afterwards.

## To check with real files

- ER `c0000` and `c4800`: open, move a bone, save, close Smithbox, open again: the keys are there. Export, and look at the clip in the game.
- The same work opened in the C# program.
- A character that plays another one's clips, such as ER `c2041`: an export changes the clips of all that share them.
- DS1R `c3290`, whose skeleton is in its chrbnd; DES, whose anibnds are there twice.
- Take a clip from another project and from a game without one.
