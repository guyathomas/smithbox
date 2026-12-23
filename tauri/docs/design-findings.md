# Findings on the first design, and where each was settled

Three critics checked the first design in December 2026. Every finding is settled; the section numbers are those of
[architecture.md](architecture.md). The full text of the findings is in the history of this file. **B** marks the ones that
blocked the start.

## Working in parallel

| # | Finding | Settled |
|---|---|---|
| 1 B | One generated bindings file per crate has several writers | §4.3: one file per module |
| 2 B | The base contract has no crate and no owner | §2, §4, §5: `sb-contract`, written by arch-scaffold |
| 3 B | The map query engine sits behind the editors that need it | §2, §14: map-query-core in `sb-maps`. `MsbMassEditApplier` is in it, `MsbFieldPicker` stays with the windows |
| 4 B | Reading maps needs the Map Editor | §2: map-read in `sb-maps`; open maps through `OpenMaps`; all services named with their owners |
| 5 B | The banks of the Map Editor depend on each other | §14: havok banks, companion banks, collision world, in that order; `MapBank` |
| 6 B | `ed-preview` and `ed-facegen` need each other | §14: core-composition takes the two FaceGen classes; `ModelRig` moves to renderer-animation-data |
| 7 B | Viewport packages need others of the same stage | §13, §14: core-preview-tools in wave 4; havok-pose-layers in `sb-clip` |
| 8 | Map tools before the map's viewport | §14: maptools-create-prefab, -display-groups and -transform in wave 5, after map-scene |
| 9 | The map list needs parts of a later package | §14: map-list-ui takes them |
| 10 | Same file names in shared folders | §12: full package id there |
| 11 | Stages hold work back | §13: a package starts when its dependencies are there; `packages.tsv` |
| 12 | No rule for parallel builds | §12: three build slots |
| 13 | Two owners for the canvas, none for the timeline | §3, §14: renderer-presenter, and core-timeline |
| 14 | map-scene and map-session are too big | §14: map-scene-dressing and map-entities split off |

## Fidelity to the C#

| # | Finding | Settled |
|---|---|---|
| 1 B | Commands without a project, and several open projects | §4.1, §4.2: app and project handlers, `ProjectId` on every call, event and task; settings are shared snapshots |
| 2 | A preview was a step in the history | §5.1: `live`, `trial`, and temporary transforms for gizmos. `preview` is gone |
| 3 | History operations were missing | §5.2 |
| 4 | DS2 generators are param rows of two editors | §5.4: they belong to `ParamBanks` |
| 5 | A target couldn't say which document | §4.6: ids are unique in a project, so `Target` stays as it was |
| 6 | Ctrl shortcuts acted while typing | §10: none does, but for a marked few |
| 7 | No file dialogs | §2: `Platform` |
| 8 | The upgrade was shown as undoable | §4.7 has another example; §5.1: `replace` |
| 9 | Undo couldn't move the selection | §5: `Changes.reveal` |
| 10 | Search boxes filtered only when left | §10: `SearchField` |

## Feasibility

| # | Finding | Settled |
|---|---|---|
| 1 | WebView2 will block the frame socket | §9: permission, switches and a fallback. Not run on WebView2 yet: part of the gate |
| 2 | HTML5 drag doesn't work on Windows | §3 |
| 3 | A text field wrote to the wrong object | §10: `target` |
| 4 | A dead page isn't noticed | §6: watchdog |
| 5 | No dialog dependency | §2: tauri-plugin-dialog, in `app` only |
| 6 | Cmd+Q skips the question on macOS | §3. The Dock's Quit stays open (§15) |
| 7 | Cursor grab isn't a general fallback | §10: per platform |
| 8 | WebKit loses an edit when the field is removed | §10: also applied in `onDestroy` |

## Taken differently from what was proposed

- **Parallel 3:** no crate of its own for the query engine. It shares `sb-maps` with map reading and metadata, which it needs.
- **Parallel 7:** the playback logic of `AnimationPreviewPanel` stays in core-preview-tools. That package now comes before all its
  users, so splitting it gains nothing.
- **Parallel 8:** display groups moved as a whole, not only the viewport half.
- **Parallel 12:** three shared build folders, since a folder per worktree would build wgpu and Tauri again for each.
