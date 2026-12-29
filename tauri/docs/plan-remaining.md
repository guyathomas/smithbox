# Remaining verification and integration

At `39e08f1bc`, main contained 206 of 262 packages. The tables preserve the remaining 31 wave 5 and 25 wave 6 packages
and their dependencies at that point. The [local progress table](PROGRESS.md#local-integration) records the implementation
and tests for each area. A local implementation still needs review, combined checks and integration on main.

- Wave 5 has local implementations for the remaining map tools, model tools and editor viewports. Recheck
  lighting, rendering controls, preview capture and map saves together with the incoming changes from #146.
- Wave 6 has local implementations of the nine merge tools, the MCP and Soapstone integrations, the map ports,
  character scaling, developer tools and release packaging. Review the checks for each package before merging it.
- Five Windows reloaders have editor-side file checks only. They cannot apply changes to a running game.
- The native surface decision depends on the hardware results for W13. Keep the WebView path until that decision.

The size in the tables is in lines of C#. What each package has to do is in the table or list of its area (`map-<area>.md` or `map-<area>-2.md`), and what it needs in
[packages.tsv](packages.tsv). [HANDOVER.md](HANDOVER.md) says how to work on one.

## Checks with real data

G1 to G4, O1 and O2 in [to-verify](PROGRESS/to-verify.md) cover reading and saving with real game files and the real
Oodle library. Start there, since those checks apply to every editor. Use copies and compare untouched data after saving.
Record the graphics adapter, backend and frame timings for W13.

## Step 1: maps and models can be worked on (wave 5)

These tools build on the Map Editor and the viewport. Verify each against its C# counterpart, including undo and save/reopen where applicable.

| Package | Size | What it brings |
|---|---|---|
| maptools-transform | 4,060 | Move, rotate, duplicate, replicate, scramble, snap to the floor |
| maptools-create-prefab | 3,863 | Creating objects, prefabs |
| maptools-visibility-overlays | 4,411 | Hiding and filters, icons of regions, outlines of map tiles, compass |
| maptools-display-groups | 4,298 | Display and draw groups, assigned by collision |
| maptools-collision-ui | 5,042 | The Collision Editor |
| maptools-nav-ui-view | 3,656 | Navigation meshes in the view, their links and checks |
| maptools-first-person-ui | 1,942 | Walking through a map, recording the camera |
| maptools-asset-variant | 3,624 | Variants of assets; the Model Editor has the same panel |
| maptools-edge-walls | 3,127 | Sekiro's ledges and walls |
| maptools-forbidden-regions | 1,580 | Elden Ring's regions without saving or multiplayer |

Then what builds on them:

| Package | Size | After |
|---|---|---|
| maptools-collision-create | 3,421 | maptools-collision-ui |
| maptools-light-shell | 1,429 | maptools-collision-create |
| maptools-nav-ui-edit | 3,562 | maptools-nav-ui-view |
| maptools-nav-ui-nvm, maptools-nav-ui-ngp | 5,616 | maptools-nav-ui-edit |
| maptools-browsers-validation | 2,746 | maptools-asset-variant |
| visual-model-collision | 3,684 | maptools-collision-ui |
| visual-model-edge-grass | 3,501 | maptools-edge-walls |
| visual-model-preview-tools | 1,005 | maptools-asset-variant |
| visual-model-snapshots | 1,604 | nothing more |

## Step 2: the other editors get their 3D view (wave 5)

| Package | Size | After |
|---|---|---|
| visual-fx-viewport | 5,156 | nothing more. Five others wait for it, so it comes first |
| script-tae-playback | 4,929 | nothing more |
| havok-anim-viewport | 1,732 | nothing more |
| havok-behavior-viewer | 1,312 | nothing more |
| script-gparam-viewport | 1,524 | nothing more. `ed-map/src/lighting` takes an edited GPARAM already |
| visual-facegen-viewport | 2,138 | nothing more |
| maptools-live-preview | 1,341 | visual-fx-viewport. It also brings the lights of BTL files into the picture |
| visual-projectile-ui | 2,793 | visual-fx-viewport |
| script-cutscene-viewport | 4,897 | visual-fx-viewport |
| script-tae-effects-combo | 3,467 | script-tae-playback, visual-fx-viewport |
| script-lua-viewport | 5,102 | script-tae-effects-combo |

## Step 3: merging mods (wave 6)

The single-editor merges follow the existing `script-text-merge` example. Verify the full-mod merge after the editors it depends on.

| Package | Size | After |
|---|---|---|
| script-emevd-merge, script-esd-merge, script-tae-merge, script-gparam-merge | 15,169 | nothing more |
| visual-fx-merge, visual-material-merge | 4,761 | nothing more |
| havok-behavior-merge | 3,040 | nothing more |
| param-merge | 3,211 | nothing more |
| param-merge-full-mod | 2,913 | all of the above but havok-behavior-merge |

## Step 4: the running game, other programs, ports (wave 6)

| Package | Size | What it brings |
|---|---|---|
| script-text-reloader, script-gparam-reloader, visual-material-reloader, visual-fx-reloader, visual-scaleform-reloader | 8,111 | Changes show in the running game. Windows only, and only the maintainer can try them |
| core-mcp-tools-data, core-mcp-tools-scripts, core-mcp-tools-scene | 12,520 | The tools of the MCP server |
| core-soapstone | 7,080 | The connection with DarkScript and others |
| maptools-port-core, then maptools-port-ds3 and maptools-port-ernr | 9,078 | Maps from one game to another |
| visual-character-scale | 3,435 | Scaling characters |
| havok-dev-tools | 4,377 | Tools for developers |

## Step 5: release (wave 6)

1. `core-updater-release` (885): packaging, the check for a new version.
2. `renderer-native-surface`: only if `W13` shows that the 3D view is too slow in the web view.
3. A run of `tauri.yml` on Windows and macOS, as the local checks can't show faults there (see [PROGRESS.md](PROGRESS.md#what-the-local-checks-cant-show)).
4. What is open under "Known and still open" in [PROGRESS.md](PROGRESS.md#known-and-still-open), and what the maintainer's list has found.
5. Then the C# application can go to `.archive`, with its parity generators. That is the maintainer's decision.

## What cost time, for whoever goes on

- The full check (`sh tauri/ci/check.sh`) takes a little over an hour, half of it for the tests, and needs 40 GB of free disk. Two packages that
  belong together in one pull request need it once.
- Some earlier filtered runs of `sb-render`’s `viewport_host` ended with signal 11 after reporting success.
  The tests now wait for the close worker to finish before releasing the GPU. The earlier crash did
  not reproduce in 18 baseline processes. The full test binary and 30 filtered processes passed after
  adding the wait. If it recurs, record the filter, graphics backend and driver.
- `traps.md` has the rest.
