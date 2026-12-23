# Progress

What is done, what is being worked on and what comes next. Every pull request of the rewrite updates this file, so main always
says where the work is. The order and content of the packages is in [waves.md](waves.md) and [packages.tsv](packages.tsv);
how to continue the work is in [HANDOVER.md](HANDOVER.md).

**Now:** wave 1, the first version that runs. The foundation is there; the lists of params and rows are missing, so the Param
Editor can't be used yet.

**Next:** the lists, second-agent checks of the packages below that have none, then a Windows build for the maintainer to test.

## Waves

| Wave | Content | Packages | State |
|---|---|---|---|
| Milestones 1 to 3 | Binary reading, containers, params, scripts, text, models, textures, Havok | | Merged: #1, #2, #3 |
| | Plan, maps of the C# code, design | | Merged: #4, #5 |
| 0 | Elden Ring maps, effects, remaining file formats | 12 of 12 | Merged: #6 |
| 0b | Maps of the other nine games | 6 of 6 | Merged: #8 |
| 1 | Foundation, window, project screen, Param Editor | 15 of 16 written, 7 checked | In progress: #7 |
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
| core-ui-kit | Interface components | yes | |
| core-project-model | Projects, file lists, aliases | yes | yes |
| core-save-undo | Undo, saving, recovery after a crash | yes | yes |
| core-app-host | Open projects, tasks, log | yes | |
| core-props | Property grid | yes | |
| core-shell-ui | Menus, panels, shortcuts | yes | |
| core-project-ui | Creating, opening and changing projects | yes | |
| param-assets | Param definitions and names | yes | yes |
| param-bank | Loading and saving params | yes | yes |
| param-edit-core | Editing fields and rows | yes | |
| param-search-engine | Search in params, rows and fields | yes | |
| param-ui-shell-lists | Lists of params and rows | | |
| param-ui-fields | The fields of a row | yes | |

## Never tried yet

- A real game file. Everything is compared with what the C# writes from made-up data.
- A real Oodle library (Kraken compression: Sekiro, Elden Ring, Armored Core VI, Nightreign).
- The program in its Windows window. CI builds it and runs the tests on Windows, without opening it.

The maintainer tests these with the first usable Windows build. What to check is at the end of [wave-1.md](wave-1.md).

## Known and still open

| What | Where it belongs |
|---|---|
| Leaving a text field can move the page, so that the button being pressed loses its click. Solved for the project screen only | core-ui-kit |
| Saving a large regulation takes 5 to 9 seconds, nearly all of it compression on one thread. Several threads would take about 2; try the result in a game first | sb-containers |
| The compression setting offers ZSTD and Kraken for Dark Souls games that can't read them, as in C# | core-project-ui |
| Params that the C# saved to `gameparam_nt.parambnd.dcx` for Duskbloods aren't picked up, and nothing says so | param-bank |
| A Windows set to Simplified Chinese (`zh-CN`) starts in English, as in C# | core-settings |
| References to a renamed map event must follow the new name | map-entities, wave 3 |
