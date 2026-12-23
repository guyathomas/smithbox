# Progress

What is done, what is being worked on and what comes next. Every pull request of the rewrite updates this file, so main always
says where the work is. The order and content of the packages is in [waves.md](waves.md) and [packages.tsv](packages.tsv);
how to continue the work is in [HANDOVER.md](HANDOVER.md).

**Now:** wave 1, the first version that runs, is complete. The maintainer tests it on Windows with real game files; what to check is at
the end of [wave-1.md](wave-1.md).

**Next:** the faults that this test finds, and wave 2, of which the parts below already run side by side.

## Waves

| Wave | Content | Packages | State |
|---|---|---|---|
| Milestones 1 to 3 | Binary reading, containers, params, scripts, text, models, textures, Havok | | Merged: #1, #2, #3 |
| | Plan, maps of the C# code, design | | Merged: #4, #5 |
| 0 | Elden Ring maps, effects, remaining file formats | 12 of 12 | Merged: #6 |
| 0b | Maps of the other nine games | 6 of 6 | Merged: #8 |
| 1 | Foundation, window, project screen, Param Editor | 16 of 16 written and checked | Merged: #7, #10 |
| 2 | Engines, shared services, renderer core | 0 of 42 | |
| 3 | Editor backends, param tools, first viewport | 0 of 59 | |
| 4 | Editor interfaces, rest of the renderer | 0 of 66 | |
| 5 | Everything with a viewport, map and model tools | 0 of 36 | |
| 6 | Merges, running game, servers, game ports, release | 0 of 25 | |

## Wave 1

"Checked" means that a second agent compared it with the C# and tried to break it, and that its findings are fixed.

| Package | What it is | Written | Checked |
|---|---|---|---|
| arch-scaffold | Shared contract, window, build | yes | yes |
| core-vfs | Reading game archives, writing project files | yes | yes |
| core-settings | Settings, shortcuts, themes, languages | yes | yes |
| core-ui-kit | Interface components | yes | yes |
| core-project-model | Projects, file lists, aliases | yes | yes |
| core-save-undo | Undo, saving, recovery after a crash | yes | yes |
| core-app-host | Open projects, tasks, log | yes | yes |
| core-props | Property grid | yes | yes |
| core-shell-ui | Menus, panels, shortcuts | yes | yes |
| core-project-ui | Creating, opening and changing projects | yes | yes |
| param-assets | Param definitions and names | yes | yes |
| param-bank | Loading and saving params | yes | yes |
| param-edit-core | Editing fields and rows | yes | yes |
| param-search-engine | Search in params, rows and fields | yes | yes |
| param-ui-shell-lists | Lists of params and rows | yes | yes |
| param-ui-fields | The fields of a row | yes | yes |

## Wave 2: running side by side

| Stream | Packages | State |
|---|---|---|
| Lua | script-lua50-compiler, script-luadec-core, -passes, -hks, script-lua-lang | started |
| Havok geometry and collision | havok-geometry-read, havok-geometry-build, maptools-collision-geometry | started |
| Recast and nav mesh | maptools-recast, then maptools-nav-* after havok-geometry-read | started |
| Animation and textures | havok-anim-codec, visual-texture-codec | started |
| Effects and FBX | visual-fx-model, visual-fx-runtime, visual-fbx | started |
| Sound | script-sound-formats | started |
| 3D frame speed | renderer-gpu-core, renderer-presenter | started |
| Code editor and timeline | core-code-editor, core-timeline | started |
| Settings, shortcut, alias and enum pages | core-preferences-ui, core-metadata-ui | started |
| Running game, reading files as the game does | core-game-link, core-game-read-formats, core-game-read-havok | started |
| Text backend and MCP server | script-text-core, core-mcp-host | started |
| Viewport camera, selection, resource definitions | renderer-math-camera, renderer-undo-selection, renderer-locators, renderer-material-definitions | started |
| Map loading (wave 3) | map-read, map-meta, map-query-core | started |
| Mass edit and param tables (wave 3) | param-mass-edit-engine, param-ui-tables, param-ui-mass-edit | started |
| Finders, comparison, CSV (wave 3) | param-finders-compare, param-data-transfer | started |
| Upgrader, delta patches, Armored Core assembly (wave 3) | param-upgrader, param-delta-patcher, param-ac-assembly | started |

Shared by several streams:

- The arithmetic of .NET's `System.Numerics`, `sb_io::numerics`: merged, #9
- Additions of a crate without an editor to each project, the mark of automatic saves, and overlays above the editors: #12

## Never tried yet

- A real game file. Everything is compared with what the C# writes from made-up data.
- A real Oodle library (Kraken compression: Sekiro, Elden Ring, Armored Core VI, Nightreign).
- The program in its Windows window. A run of `tauri.yml` builds it and runs the tests on Windows, without opening it.

The maintainer tests these with the first usable Windows build. What to check is at the end of [wave-1.md](wave-1.md).

## What the local checks can't show

Pull requests are checked on Linux only. The code for Windows and macOS is type-checked there, but its tests don't run, so a run of
`tauri.yml` comes before every build that the maintainer gets. Earlier runs found faults that Linux didn't show:

- names of files that differ only in case, and files that are in use or just being removed
- line endings and `\` in paths that tests compare
- the program with its window, and the C and C++ libraries built with Microsoft's compiler
- DirectX 12, WebView2 and the real Oodle library

Last run on Windows that passed: 2026-12-23, #10.

## Known and still open

| What | Where it belongs |
|---|---|
| Saving a large regulation takes 5 to 9 seconds, nearly all of it compression on one thread. Several threads would take about 2; try the result in a game first | sb-containers |
| The compression setting offers ZSTD and Kraken for Dark Souls games that can't read them, as in C# | core-project-ui |
| Params that the C# saved to `gameparam_nt.parambnd.dcx` for Duskbloods aren't picked up, and nothing says so | param-bank |
| A Windows set to Simplified Chinese (`zh-CN`) starts in English, as in C# | core-settings |
| Text typed in the field search less than 150 ms before another param is chosen may land on that param | param-ui-fields |
| When the check for unsaved changes fails at exit, the program asks before it closes; C# closes. **For the maintainer to confirm** | core-shell-ui |
| The tooltips of Save All and Cancel in that question are missing | core-ui-kit |
| The Edit dialog of a row makes two undo steps when both ID and name change | param-ui-shell-lists |
| Selected rows that a search hides stay selected, so Delete removes them too, as in C#. The row menu shows the count | param-ui-shell-lists |
| The row name tool can't take names from referenced rows and texts yet (Inherit, Proliferate) | param-references, wave 3 |
| References to a renamed map event must follow the new name | map-entities, wave 3 |
