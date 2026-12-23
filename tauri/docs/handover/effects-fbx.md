# Effects and FBX: where they stand and what comes next

For whoever goes on with the packages `visual-fx-*`. Nothing here needs knowledge of an earlier session.

## Done

| Package | Where | Report |
| --- | --- | --- |
| visual-fbx | `crates/sb-fbx` | `formats/fbx.md`, `formats/fbx-check.md` |
| visual-fx-model | `crates/sb-fxmodel`, `src/fx_model` | `formats/fx-model.md`, `formats/fx-model-check.md` |
| visual-fx-runtime, part 1 | `crates/sb-fxmodel`, `src/fx_runtime` | `formats/fx-runtime.md`, `formats/fx-runtime-check.md` |
| visual-fx-core | `crates/ed-fx`, `src/core` | `formats/fx-core.md`, `formats/fx-core-check.md` |

Each was written by one agent and checked by another, against the C# app with made-up files. Where a report and its check differ, the
check is right. No real game file was ever read, nothing was ever drawn, and only Linux was tried.

## Next, in this order

### 1. visual-fx-runtime, part 2: the effects of the older games

Without it, the preview can only play effects of DS3, Sekiro, Elden Ring, AC6 and Nightreign. It isn't started.

- C#: `src/Smithbox.Program/Editors/FX Editor/Runtime/FfxEffectDefBuilder.cs` (1,040 lines) makes the definitions that part 1 already
  plays from an effect of DES, DS1, DS1R, DS2, DS2S or BB. Its first comment says which action becomes what and which choices are
  guesses: keep both. `Viewport/FxPreviewRuntime.cs` shows the call.
- One entry for the viewport, `FxEffectDef::from_effect(&FxEffect)`: effects of the newer games go to `from_fxr`, the others to the new
  builder. Its `ItemId`s are those of the model, so that hidden and highlighted nodes work.
- The types are ready for it: `FxStateLogic::Exits` and `UntilChildrenEnd`, `FxProxyTarget::Inline`, `FxConfigDef::emission_time`,
  `FxEffectDef::unmapped`, `FxModelKind::Older`. `formats/fx-runtime.md`, "Api", says what each is for.
- Watch: called effects, files with several roots, loops over shared nodes (C# has `seen` sets and depth limits), curves with one key,
  units, floats stored as the bits of an int.
- Compare the definitions with C#'s for all fixtures of `sb-fx` and for made-up effects that reach each branch, then the simulation, as
  `tests/fx_runtime*.rs` do.

### 2. visual-fx-edits: the edit commands, undo and lookups

Not started. All it needs is there: `visual-fx-core`, `param-bank`, `map-query-core`.

C#, in `src/Smithbox.Program/Editors/FX Editor/`: `Actions/*.cs` (16 files, 990 lines) and in `Framework/`: `FxClone`, `FxNodeOps`,
`FxSlotOps`, `FxStateOps`, `FxProxyOps`, `FxCompare`, `FxTemplates`, `FxNotes`, `FxFavorites`, `FxClipboard`, `FxNames`, `FxProjectCheck`,
`FxUsage`, `FxExternalReferences`, `FxLiveEdit` (2,200 lines). Much of the node and slot work is already in `fx_model`, so read
`formats/fx-model.md` first.

A design that fits what is there:

- **An edit of values or of an exit:** `snapshot` of the item before and after, `restore` for undo and redo.
- **An edit of the structure:** keep the `Arc<FxEffect>` from before and from after. A `Clone` keeps the ids of all items, so the
  selection stays valid. `restore_file` reads the bytes again and gives new ids, which is why C# clears the selection there.
- **Deleting, adding, replacing an effect, and which binders it is in:** a call of `FxBank` and the call that takes it back.
- **Extract to a new effect:** the node becomes a proxy, and the new effect goes in the bank, as one step of undo.
- **Dragging a value:** the live edits of `sb-edit`, so that a drag is one step.
- **Used By** (`FxUsage`): a background task over copies of all effects. An effect that can't be read is logged and left out.
  Effects that are loaded count as they are now, not as at the scan.
- **References from time acts and maps** (`FxExternalReferences`): takes minutes, so only when asked, as a task that can be cancelled.
  Kept in a file and marked as out of date when a file of the project is newer.

Files in the project that have to stay readable by the C# app: `.smithbox/Project/FX/Favorites.json`, `Notes/<name of the effect
file>.json`, `Templates/<game>/<name>.fxr` and `References.json`. A deleted template or an emptied note goes to an `.archive` folder beside it.

### 3. The rest

`visual-fx-ui-list` and `visual-fx-ui-tree` (wave 4), `visual-fx-viewport` (5), `visual-fx-merge` and `visual-fx-reloader` (6). The map
`map-visual.md` (from line 300) says what each does. `packages.tsv` has their dependencies. The pages need commands and events for
the bank, which `ed-fx` doesn't have yet, and saving only the selected effects (`SaveScope::Current`).
