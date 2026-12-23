# Handover: effects and FBX

For whoever goes on with the packages `visual-fx-*`. It needs no knowledge of the earlier sessions. Paths are from `tauri/`.

## Done

| Package | Where | Pull request | Reports |
|---|---|---|---|
| visual-fbx: reading and writing FBX files | `crates/sb-fbx` | 19, merged | `docs/formats/fbx.md`, `fbx-check.md` |
| visual-fx-model: one model over the effects of all eleven games | `crates/sb-fxmodel`, `src/fx_model` | 71 | `fx-model.md`, `fx-model-check.md`, `fx-model-older-check.md` |
| visual-fx-runtime, part 1: the simulation, for DS3, Sekiro, Elden Ring, AC6, Nightreign | `crates/sb-fxmodel`, `src/fx_runtime` | 71 | `fx-runtime.md`, `fx-runtime-check.md` |
| visual-fx-core: the FX Editor's list of effects, loading and saving | `crates/ed-fx`, `src/core` | 71 | `fx-core.md`, `fx-core-check.md` |

Each was written by one agent and checked by another, against the C# app with made-up files. Where a report and its check differ, the
check is right. There is no window for any of it yet. Nothing is unfinished on another branch or only on a machine.

## Next, in this order

### 1. visual-fx-runtime, part 2: the effects of the older games

Not started. Without it, the preview can't play effects of Demon's Souls, Dark Souls 1 and 2 and Bloodborne.

- C#: `src/Smithbox.Program/Editors/FX Editor/Runtime/FfxEffectDefBuilder.cs` (1,040 lines) makes the definitions that part 1 already
  plays. Its first comment says which action becomes what and which choices are guesses: keep both. `Viewport/FxPreviewRuntime.cs`
  shows the call.
- One entry for the viewport, for example `FxEffectDef::from_effect(&FxEffect, ..)`: effects of the newer games go to `from_fxr`, the
  others to the new builder. Its `ItemId`s are those of the model, so that hidden and highlighted nodes work.
- The types are ready: `FxStateLogic::Exits` and `UntilChildrenEnd`, `FxProxyTarget::Inline`, `FxConfigDef::emission_time`,
  `FxEffectDef::unmapped`, `FxModelKind::Older`. "Api" in `fx-runtime.md` says what each is for.
- Watch: called effects, files with several roots, loops over shared nodes (C# has `seen` sets and depth limits), curves with one key,
  units, floats stored as the bits of an int.
- Compare the definitions with C#'s for the fixtures of `sb-fx` and for made-up effects that reach each branch, then the simulation,
  as `tests/fx_runtime*` do.

### 2. visual-fx-edits: edit commands, undo and lookups

Not started. What it needs is there: visual-fx-core, param-bank, map-query-core.

C#, in `src/Smithbox.Program/Editors/FX Editor/`: `Actions/*.cs` (16 files, 990 lines) and in `Framework/` `FxClone`, `FxNodeOps`,
`FxSlotOps`, `FxStateOps`, `FxProxyOps`, `FxCompare`, `FxTemplates`, `FxNotes`, `FxFavorites`, `FxClipboard`, `FxNames`,
`FxProjectCheck`, `FxUsage`, `FxExternalReferences` and `FxLiveEdit` (2,200 lines). A part of it is already in `fx_model`: read "Ported"
and "Not ported" in `fx-model.md` first.

A design that fits what is there:

- **An edit of values or of an exit:** `snapshot` of the item before and after, and `restore` for undo and redo.
- **An edit of the structure:** keep the `Arc<FxEffect>` from before and from after. A `Clone` keeps the ids of all items, so the
  selection stays valid. `restore_file` reads the bytes again and gives new ids, so don't use it for undo.
- **Adding, deleting or replacing an effect, and which binders it is in:** a method of `FxBank` and the one that takes it back.
- **Extract to a new effect:** the node becomes a proxy and the new effect goes in the bank, as one step of undo.
- **Dragging a value:** the live edits of `sb-edit`, so that a drag is one step.
- **Used By** (`FxUsage`): a background task over copies of all effects. One that can't be read is logged and left out. Loaded effects
  count as they are now, not as at the scan. `usage::resources` is slow for Dark Souls 1 and Bloodborne: 0.7 ms for a 34 KB file.
- **References from time acts and maps** (`FxExternalReferences`): takes minutes, so only when asked, as a task that can be cancelled.
  Kept in a file, and marked as out of date when a file of the project is newer.

Project files that the C# app has to be able to read as well, in `.smithbox/Project/FX/`: `Favorites.json`, `Notes/<name of the effect
file>.json`, `Templates/<game>/<name>.fxr` and `References.json`. Deleted templates and emptied notes go to an `.archive` folder beside
them.

### 3. The rest

`visual-fx-ui-list` and `visual-fx-ui-tree` (wave 4), `visual-fx-viewport` (5), `visual-fx-merge` and `visual-fx-reloader` (6).
`docs/map-visual.md`, from line 300, says what each does; `docs/packages.tsv` has what they depend on. For the pages, `ed-fx` still
needs commands and events, and a save of only the selected effects (`SaveScope::Current`).

## What other packages have to know

- **renderer-fx, visual-fx-viewport:** "Api" in `fx-runtime.md`. The runtime has no clock, no threads and no graphics: the viewport gives
  it seconds and reads out what to draw. To go back in time, make a new instance with a new context.
- **visual-texture-codec:** importing a texture as an effect's resource needs an encoder. `ed-fx` has the trait `TextureCodec` for it, and
  nothing implements it yet.
- **visual-fx-merge, param-merge-full-mod:** two effects are the same if `diff` finds nothing. What it doesn't see on purpose is listed in
  both checks of the model. `ed_fx::core::binders` works on the binders of a mod without a project.
- **param references and the like:** `ed-fx` answers `Link::Effect` (see `sb_core::reference_helpers`), so a field with the id of an
  effect shows its name. Until something starts `index`, which the page of the effect list will do, the answer is `Reading`.
- **FBX export of the Animation Editor:** `sb-fbx` is finished and waits for a user.

## Traps

- The program reads `src/Smithbox.Data/Assets/FXR` while it runs, and the tests of `ed-fx` read it too. The list of folders for the
  Windows package in `.github/workflows/tauri.yml` has to contain `FXR`. Without it the FX Editor fails to load in that package, with an error
  in the log. The other editors aren't affected.
- With `UnsavedRule::AnyEdit`, which the bank uses, an effect stays unsaved after an undo.
- What is read of a binder without the project's lock must not go in the bank if a save began meanwhile: compare `FxBank::saves()`, as
  `index_binder` does. Two entries can have the same id, a deleted one and a new one. More of this is at the end of `fx-core-check.md`.
- Decide with `SaveScope::Current`: if only some effects are saved, those that were moved and weren't chosen are still removed from their old
  binders, as in C#. If the user then closes without saving, they are gone from the mod. The place is `FxBank::removals`.
- `FxRuntimeContext` has a private field: make it with `default()` and change what you need.
- A generator that saves with the C# app has to turn off `Project_Check_Files_On_Save`, or the check for the game refuses its made-up
  binders.
- All fixtures of a crate may be 2 MB together. `sb-fxmodel` has 1.5 MB, so part 2 of the runtime has about 0.5 MB.
- The C# app crashes on a damaged effect with a node that contains itself. Leave such files out of a comparison.

## Never verified

- No real game file was ever read, nothing was ever drawn, and only Linux x64 was tried.
- The checks of the model were cut short: damaged files weren't tried in a release build, and the generators for the older games weren't
  run with other random numbers.
- In the bank, four C# files were only compared through the author's fixtures (`FfxBinders`, `FfxEffectTable`, `FxResourceFiles`,
  `FxResourceImport`), and no effect of Dark Souls 1 or Bloodborne was changed in it. Binders with Oodle were never read.
- In the runtime, 317 of 979 places for deliberate faults were never tried, and runs were compared for less than 5 seconds. An effect at the
  limits, with only trails, can use about 900 MB.

For the maintainer's list in `PROGRESS.md`:

| What to try | Rests on it |
|---|---|
| FBX: an animation with a mesh, exported, opens in Blender, and one saved by Blender can be imported (already there as G10) | FBX export and import |
| With the first effect window, for each game: all effects are listed, with the same names and binders as in the C# program, and how long the first listing takes in Elden Ring | the bank |
| An effect opened, changed and saved: the game and the C# program show only that change. Also in a Dark Souls 2 project, which has tables beside the effects, and in Elden Ring, whose binders need Oodle | every save of effects |
| Dark Souls 2: delete an effect, save, restore it, save: its record is in the tables again. Any game: move an effect to another binder and save; import a texture, save, import another | saving moved, deleted and imported things |
| With the preview: an effect of each game looks as in the C# program and as in the game | the simulation |
