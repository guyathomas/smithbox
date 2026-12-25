# Progress

What is done, what is being worked on and what comes next. Every pull request of the rewrite updates this file, so main always
says where the work is. The order and content of the packages is in [waves.md](waves.md) and [packages.tsv](packages.tsv);
how to continue the work is in [HANDOVER.md](HANDOVER.md).

**Now:** the pull requests that were open on 2026-12-23 are joined with main. What is left is under [Not merged](#not-merged).

**Next:** see "What comes next" in [HANDOVER.md](HANDOVER.md). The maintainer's checks on Windows come later and hold up nothing
(2026-12-23); they are collected in [To verify](#to-verify-by-the-maintainer).

## Waves

| Wave | Content | Packages | State |
|---|---|---|---|
| Milestones 1 to 3 | Binary reading, containers, params, scripts, text, models, textures, Havok | | Merged: #1, #2, #3 |
| | Plan, maps of the C# code, design | | Merged: #4, #5 |
| 0 | Elden Ring maps, effects, remaining file formats | 12 of 12 | Merged: #6 |
| 0b | Maps of the other nine games | 6 of 6 | Merged: #8 |
| 1 | Foundation, window, project screen, Param Editor | 16 of 16 written and checked | Merged: #7, #10 |
| 2 | Engines, shared services, renderer core | 38 of 42 | |
| 3 | Editor backends, param tools, first viewport | 57 of 59 | |
| 4 | Editor interfaces, rest of the renderer | 10 of 66 | |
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

## Waves 2 and 3

"Merged" also means checked by a second agent, with its findings fixed. Packages that aren't named here haven't been begun.

| Area | Merged | Ready or unfinished, see below | Page |
|---|---|---|---|
| Param Editor | param-references #53, param-upgrader, param-delta-patcher and param-ac-assembly #39, param-finders-compare and param-data-transfer #61, param-mass-edit-engine and param-ui-tables #66, param-ui-mass-edit #75, param-weapon-generator #104, param-reloader #105 | | [weapon generator](packages/param-weapon-generator.md), [reloader](packages/param-reloader.md), [references](handover/references.md), [finders and CSV](handover/param-finders-data-transfer.md), [mass edit and tables](handover/param-mass-edit-tables.md) |
| Shared interface | core-preferences-ui #16, core-metadata-ui #27, core-reference-helpers #32, core-code-editor and core-timeline #43, core-composition #92 | | [code editor and timeline](handover/code-editor-and-timeline.md) |
| Running game, file checks | core-game-link #47, core-event-flags #112, core-game-read-formats and core-game-read-havok #60 | | [game link](handover/game-link-and-file-checks.md), [event flags](packages/core-event-flags.md) |
| Text, MCP server | script-text-core #31, script-text-ui #110, script-text-tools #111, script-text-merge #111, core-mcp-host #49 | | [page](packages/script-text-ui.md), [tools](packages/script-text-tools.md), [merge](packages/script-text-merge.md) |
| 3D view | renderer-gpu-core #25, renderer-math-camera and renderer-material-definitions #26, renderer-locators #21, renderer-undo-selection #48, renderer-presenter #46, renderer-textures #58, renderer-animation-data #70, renderer-scene-core #78, renderer-resources #79, renderer-scene-pipeline #81, renderer-shaders-basic #82, renderer-flver-geometry #83, renderer-flver-materials #84, renderer-lighting #85, renderer-shaders-flver-base and -surfaces #86, renderer-mesh-proxies #87, renderer-debug-primitives #88, renderer-gizmos-grids #89, renderer-viewport-host #90, renderer-viewport-ui #91 | | [3D view](handover/3d-view.md) |
| Maps | map-read and map-meta #17, map-query-core #33, map-session and map-entities #67, map-actions #77, map-placement-rules #96, map-check-search #97, map-havok-banks #98, map-ds2-generators #99, havok-break-data #100 | | [maps](handover/map-editor.md) |
| Collision and navigation | havok-geometry-read #18, havok-geometry-build #30, maptools-collision-geometry #35, maptools-recast and maptools-nav-model #56 | maptools-nav-rules, -nvm, -ngp and -generate | [navigation](handover/navigation-mesh.md) |
| Event scripts, talk scripts | script-emevd-core #64, script-emevd-ui #111, script-emevd-code-tools #112, script-esd-dlse-edd #40, script-esd-core #62, script-esd-ui #113, script-esd-code #113 | | [event scripts](handover/event-scripts.md), [page](packages/script-emevd-ui.md), [tools](packages/script-emevd-code-tools.md), [talk scripts](handover/talk-scripts.md), [page](packages/script-esd-ui.md), [code](packages/script-esd-code.md) |
| Time acts | script-tae-data #36, script-tae-edit #68, script-tae-ui-lists, script-tae-ui-timeline and script-tae-massedit-ui #114 | | [packages/script-tae-edit.md](packages/script-tae-edit.md), [lists](packages/script-tae-ui-lists.md), [events](packages/script-tae-ui-timeline.md), [Mass Edit](packages/script-tae-massedit-ui.md) |
| Cutscenes | script-cutscene-core #106, script-cutscene-ui #116 | | [core](packages/script-cutscene-core.md), [page](packages/script-cutscene-ui.md) |
| GPARAM | script-gparam-core #57, script-gparam-ui #107, script-gparam-search-massedit #108, script-gparam-transfer #109 | | [GPARAM](handover/gparam.md) |
| Lua | script-lua50-compiler #29, script-lua-lang #37, script-luadec-* and script-lua-sim #72, script-lua-editor #115 | | [Lua](handover/lua.md), [page](packages/script-lua-editor.md) |
| Sound | script-sound-formats #11, script-sound-backend #38, script-sound-ui #115 | | [sound](handover/sound.md), [page](packages/script-sound-ui.md) |
| Models | visual-model-core #23, visual-model-edits #54, visual-model-ui-lists #121, visual-model-ui-props #122, visual-model-check-diff #122, visual-model-search-massedit #122, visual-model-transfer-export #123 | | [models](handover/model-backend.md), [lists](packages/visual-model-ui-lists.md), [properties](packages/visual-model-ui-props.md), [changes and save check](packages/visual-model-check-diff.md), [search and mass edit](packages/visual-model-search-massedit.md), [transfer and export](packages/visual-model-transfer-export.md) |
| Effects, FBX, projectiles | visual-fbx #19, visual-projectile-sim #65, visual-fx-model and visual-fx-core #71, visual-fx-edits #101, visual-fx-runtime #71 and #102, visual-fx-ui-list #123, visual-fx-ui-tree #124 | | [effects](handover/effects-fbx.md), [effect list](packages/visual-fx-ui-list.md), [effect tree](packages/visual-fx-ui-tree.md), [projectiles](handover/projectile-simulation.md) |
| Faces | visual-facegen-core #103, visual-facegen-ui #125 | | [faces](packages/visual-facegen-core.md), [pages](packages/visual-facegen-ui.md) |
| Animation, textures, materials | havok-anim-codec, havok-pose-layers, visual-texture-codec and visual-material-core #70, havok-anim-clip #93, visual-texture-core #94, havok-anim-session #95, visual-material-ui #117, visual-texture-ui #118, visual-texture-layout #119, visual-texture-gfx-ui #119, renderer-icons #120 | | [animation and textures](handover/animation-textures.md), [Material Editor](packages/visual-material-ui.md), [Texture Editor](packages/visual-texture-ui.md), [icon sheets](packages/visual-texture-layout.md), [Scaleform movies](packages/visual-texture-gfx-ui.md), [icons of params](packages/renderer-icons.md) |
| Havok files | havok-doc-model #69, havok-bank and havok-bhv-backend #73, havok-behavior-core and havok-behavior-ops #80, havok-editor-ui and havok-properties-ui #126, havok-bhv-ui and havok-behavior-views-ui #127, havok-behavior-actions-ui #128, havok-behavior-scripts #129, havok-behavior-tools #130 | | [Havok files](handover/havok-files.md), [lists](packages/havok-editor-ui.md), [properties](packages/havok-properties-ui.md), [Armored Core VI](packages/havok-bhv-ui.md), [behavior views](packages/havok-behavior-views-ui.md), [behavior actions](packages/havok-behavior-actions-ui.md), [scripts](packages/havok-behavior-scripts.md), [tools](packages/havok-behavior-tools.md) |

Shared by several areas:

- The arithmetic of .NET's `System.Numerics`, `sb_io::numerics`: merged, #9
- Additions of a crate without an editor to each project, the mark of automatic saves, and overlays above the editors: merged, #12
- How every editor reads and compresses the games' files: `containers_game`, `read_options`, `save_compression` and `compress_for_save` in `sb_project::project_model`

## Not merged

None of these has a pull request. Each needs main merged into it, a check by an agent that didn't write it, and `ci/check.sh`.

| Branch | Packages | State |
|---|---|---|
| none | maptools-nav-rules, -nvm, -ngp and -generate | Only in `unfinished.patch`, which isn't in this repository. [Navigation](handover/navigation-mesh.md) |

## To verify by the maintainer

Nothing here holds up the work. Everything was compared with what the C# writes from made-up data, on Linux. "Rests on it" is
what would have to change if the check fails. Each pull request adds its own lines.

### On Windows, with the program

| # | What to try | Rests on it |
|---|---|---|
| W1 | The program starts, shows the existing projects and the theme, and closes with the question about unsaved changes | every editor |
| W2 | In a text field: Tab, Enter and a click elsewhere keep the text, Escape drops it. A button pressed right after typing works at the first click | every editor |
| W3 | Fast keys in a large param: arrows then Delete, search then Ctrl+A. Copy and paste rows | param tools, later lists |
| W4 | The program minimised for some minutes with unsaved changes, then closed from the taskbar: does it still ask? | app-host |
| W5 | Saving while another program has the file open, and while the C# Smithbox has the same project open | every save |
| W6 | A setting, a theme and shortcuts changed here stay after a restart, and the C# Smithbox reads the same files | settings |
| W7 | Shortcuts can be bound to Ctrl+Shift with a key, a function key, held Space and the mouse's back button | shortcuts |
| W8 | The folder and file buttons beside the path settings open the system's dialogs | every file dialog |
| W9 | The tests of `sb-fbx`, `sb-viewport`, `sb-resources`, `sb-hkgeom`, `sb-collision`, `ed-text` and `sb-servers` pass on Windows, where sines and tangents can differ in the last bit and the tests allow for it. The next build started by hand shows it | nothing in the program yet |
| W10 | Models and textures are found when their names are in other case than in the game's list. Tested on Linux only | all loading of models and textures |
| W11 | With the first viewport: the camera feels as in the C# program (speed, wheel, turning, framing). Dragging an orthographic view with the middle button starts with a jump, as in C# | one line in `controls.rs`, if the jump should go |
| W12 | An alias file that another program holds open, or that is read-only: the page says so and keeps the change | aliases, enums and names given in other editors |
| W13 | `Smithbox-Frame-Speed`, a download of `tauri.yml` beside the program, opens and draws on a real card with DX12, and on one with Vulkan. Let it run to the end and send back `Smithbox-Frame-Speed.txt`; "Many textures in one draw" must say right | the whole 3D view: only a card in software on Linux has drawn so far. Below 45 pictures a second at 1080p, renderer-native-surface is needed |
| W14 | Param patches of the C# program show up in the list, and those exported here can be imported there; both use the same folder | patches |
| W15 | In AC Assembly, dragging in the colour picker changes the swatches at once, and one undo takes the whole drag back | AC Assembly, later colour fields |
| W16 | With the first viewport: a click, Shift or Ctrl with a click, and a box with Alt select what they should | selecting in the Map, Model and Time Act Editor |
| W17 | With the first viewport: undo of a step that changes several objects puts everything back. On purpose different from C# where that gets it wrong, see [undo-order.md](undo-order.md) | every combined step in those editors |
| W18 | Settings > System > MCP Server, turned on: the status says that it runs at `http://127.0.0.1:22730/mcp`, and the firewall doesn't ask. An assistant connects with "Copy Address", and one with "Copy Command Setup" | all MCP tools |
| W19 | A project whose params are older than the game: the menu bar says so in one line, and the line goes away after the upgrade | nothing |
| W20 | In the window of `Smithbox-Frame-Speed`: drag with the right and the left button and compare the feel with the C# program, also at a display scale other than 100% | renderer-presenter |
| W21 | With the first script editor: text is applied on switching tabs, hiding the panel and Ctrl+S, and not on going to another program and back. Copy, cut and paste whole lines, also from the right-click menu; Find and Replace All with an expression | every script editor |
| W22 | A German keyboard: `{` with AltGr, then Enter at once. An input method such as Japanese, in a script and in a text field | script editors, Text Editor |
| W23 | Arabic game text with tags: caret, selection and wrapping | Text Editor |
| W24 | With the first timeline: drag with Alt and with the middle button; Alt+Tab during a drag takes it back; no window menu or scrolling starts. Sharp at a display scale of 125 % and 150 %. An animation with tens of thousands of keys pans and zooms smoothly | Time Act, Animation and Cutscene Editor |
| W25 | `cargo test -p sb-process -p ed-projectile` passes on Windows | the link to the running game; the Projectile Editor and casts in time acts |
| W26 | Typing in a CSV of nearly 2 MB in the import window stays fluid. A CSV saved by Excel as "CSV UTF-8" comes back without a change, except floats that Excel rounds; with a decimal comma in Windows the import says that the delimiter seems to be `;` | CSV import |
| W27 | Exporting to a folder while Excel has one of the files open lists that file as left out and writes the others | export to folders |
| W28 | A comparison report pasted into Notepad has proper line breaks. Rules of the Modified Filter made in the C# program give the same matches here, and the other way round | comparison, the shared rules file |
| W29 | A sound plays, pauses, seeks, loops and stops, also after the headphones were unplugged. Needs `vgmstream-cli.exe` in the folder `vgmstream` beside the program | Sound Editor |
| W30 | With the first viewport: drag objects with the arrows, squares, rings and cubes, also with Ctrl for the grid and the steps, and also a grid. It feels as in the C# program | moving things in the Map and Model Editor and in every tool with handles |
| W31 | In a running game without anti-cheat: a changed param value shows after Reload Selected Param; an item, a weapon with an Ash of War, a Nightreign relic with chosen effects and a SpEffect reach the player. Steps in [param-reloader](packages/param-reloader.md) | the Param Reloader, later the reloaders of texts, GPARAM and effects |
| W32 | A cutscene of an installed game opens. After Set Length, a new actor or camera keys it is saved, and plays in the game | Cutscene Editor |
| W33 | The GPARAM Editor with an installed game: names and descriptions are there, a value and a colour can be edited, duplicated, deleted and undone, and what was saved shows in the game. Copy As makes a file that the C# program opens | GPARAM Editor |
| W34 | The Text Editor with an installed game: a name with its summary and description is changed, duplicated, deleted and undone, and what was saved shows in the game. "Go to Text" from a param row opens the right entry | Text Editor |
| W35 | The tools of the Text Editor with an installed game: search and replace, an export that the C# program imports and the other way round, Language Sync to another language. Steps in [script-text-tools](packages/script-text-tools.md) | Text Editor tools |
| W36 | The text merge with an installed game: a mod folder and another project, with the numbers that the C# program shows for them. Steps in [script-text-merge](packages/script-text-merge.md) | Text merge |
| W37 | The Event Flags tool of the Param Editor beside a running game without anti-cheat: flags that change show up, and one that is changed there changes in the game. Steps in [core-event-flags](packages/core-event-flags.md) | the event flags in every editor |
| W38 | The EMEVD Editor's tools and Code window with an installed game: a script is edited, undone and saved, a template inserted, a flag found and replaced. Steps in [script-emevd-code-tools](packages/script-emevd-code-tools.md) | EMEVD Editor tools |
| W39 | The ESD Editor with an installed game: a talk script as blocks, a value, a test and a new state edited, undone and saved, and the game runs it. Steps in [script-esd-ui](packages/script-esd-ui.md) | ESD Editor |
| W40 | The Code window of the ESD Editor with an installed game: large scripts, an edit applied, saved, opened in the C# program and run. Steps in [script-esd-code](packages/script-esd-code.md) | ESD Editor |
| W41 | The lists of the Time Act Editor with an installed game: finding all sources, a duplicated time act with its animation files, imports and exports, and the question before a save. Steps in [script-tae-ui-lists](packages/script-tae-ui-lists.md) | Time Act Editor |
| W42 | The events of an animation: the same rows, colours and values as in the C# program, dragging, editing, and links to params and effects. Steps in [script-tae-ui-timeline](packages/script-tae-ui-timeline.md) | Time Act Editor |
| W43 | Mass Edit of time acts over all sources of an installed game: how long finding and planning take, and one undo for all of it. Steps in [script-tae-massedit-ui](packages/script-tae-massedit-ui.md) | Time Act Editor |
| W44 | The Lua Editor with an installed game: the list, a script as text, an edit saved as text and compiled, a copied goal, and how long the first Global Search takes. Steps in [script-lua-editor](packages/script-lua-editor.md) | Lua Editor |

### With real game files, for each game you have

| # | What to try | Rests on it |
|---|---|---|
| G1 | A new project in an empty folder loads its params without warnings in the log | everything that reads the game |
| G2 | Change one value and save: the C# program shows that value as the only difference | every save of params |
| G3 | Add, duplicate, delete and move rows, save, open in the C# program | param tools |
| G4 | The game starts with that project and shows the change | every save |
| G5 | The games' own effects, face files and textures survive a save byte for byte. The formats are tested with made-up files only (`formats/`). There is no editor for them yet; a test that reads an installed game is planned | wave 3 and later |
| G6 | A map of each game, opened and saved without a change, is the same as the original | everything that writes maps |
| G7 | Which version the event list of Nightreign's maps has: C# writes 80 as 78, the Rust keeps it | nothing; it tells whether C# loses data |
| G8 | Collision files of each game show their triangles in the right place, and none is refused for being too large (the limit of 16,777,216 triangles is a guess) | collision and navigation tools, map viewport |
| G9 | Nav meshes of Dark Souls III and later survive an edit and a save, and the C# program opens them | every nav mesh edit |
| G10 | An animation with a mesh, exported to FBX, opens in Blender, and an animation saved by Blender can be imported. A joint whose rest pose is scaled keeps the clip's scale, which C# leaves out. Can be tried once the Animation Editor has its export | FBX export and import |
| G11 | The models, textures and collision of a map, a character, an object and a part of each game are found. Compared with C# on made-up paths only | all loading of models, textures and collision |
| G12 | Dark Souls II shows leg armor. C# looks in `/model/parts`, the shipped file lists have all 442 files in `/model/parts/leg`, so the Rust looks there | one line in `path_builder.rs` |
| G13 | Sound banks, event projects and Wwise banks of each game open and list the same sounds and events as the C# program. Steps in [script-sound-ui](packages/script-sound-ui.md) | Sound Editor, sound links in params and time acts |
| G14 | A sound replaced in Elden Ring, Nightreign or Armored Core VI plays in the game, also one that several banks have | saving in the Sound Editor |
| G15 | The materials of each game look as in the C# program. Every shader of the shipped tables was compared, but no material of an installed game | how every model is drawn |
| G16 | Aliases and enums saved here show the same names in the C# program. An enum option renamed here shows its new name at a param field with that enum | names in all editors |
| G17 | An AI script, saved compiled, runs in the game | saving compiled scripts |
| G18 | A collision mesh, box and hull made by the program load and collide in each game | collision editors, game ports |
| G19 | A collision mesh of Demon's Souls to Dark Souls II, edited and saved, opens in the C# program and still works in the game | collision editing of the older games |
| G20 | Every text file of each installed game loads and saves: `SMITHBOX_GAME_DATA=<game_data.txt> cargo test --release -p ed-text --test text_core -- --ignored --nocapture installed` | Text Editor, the names beside IDs in all editors |
| G21 | A project whose texts were saved here opens in the C# program, and the game shows the changed text; one each of Demon's Souls, Dark Souls, Dark Souls II and Elden Ring | every save of texts |
| G22 | Dark Souls II: the names in the list of text files are right, and with Portuguese as the primary language its texts load | text list and lookups of Dark Souls II |
| G23 | Once the editors answer for their data: names under fields, Ctrl+click and Ctrl+Shift+click on them, the menu of a value by right click and by Shift+F10, and picking a value from a list | all links between editors |
| G24 | A mass edit and a mass delete on maps that aren't open give the same files as the C# program does for the same inputs. For Armored Core VI this needs the real Oodle library | map mass edit, every tool that edits closed maps |
| G25 | Collision made from a map piece's model lies on the model | the Create tabs of the Collision Editor |
| G26 | Collision that was moved, cut and simplified in the editor works the same in the game | Collision Editor |
| G27 | Fall protection walls stop the player in Elden Ring and Armored Core VI | the fall protection tool |
| G28 | In the Time Act Editor, once it has its window: a character of Sekiro, Elden Ring, Armored Core VI and Nightreign opens (needs the real Oodle library), and so does the player, c0000, whose time acts are spread over several files | Time Act Editor |
| G29 | How long it takes to list all time acts of Elden Ring after the project is loaded | nothing; it tells whether the list has to be made faster |
| G30 | An event of a time act, changed and saved, shows in the game | saving time acts |
| G31 | A copy of an older Elden Ring project: check for conflicts, upgrade, save, start the game, and compare some rows with what the C# program makes of it. The same for Armored Core VI and Nightreign | param upgrader |
| G32 | Upgrade data can be made from an older `regulation.bin` | param upgrader |
| G33 | A patch with all params exports and imports in good time, with the same result as in C# | patches |
| G34 | Armored Core VI: names, parts and colours of a design are those of the C# program, and a changed and a new design show in the game | AC Assembly |
| G35 | Demon's Souls: a talk script with one changed value, saved here, shows only that change in the C# program. Now possible with the ESD Editor | saving talk scripts of that game |
| G36 | AI scripts of each game show no syntax problems, and Japanese text is right | Lua Editor, battle simulation |
| G37 | An assistant compares a param row and a text with the game's and reverts one; Smithbox can undo that; it saves | MCP tools for params and texts |
| G38 | An assistant reads 16 bytes of a large `.bdt` and gets them at once | MCP tools for files |
| G39 | `Smithbox.exe --mcp-capture ER --game-data game_data.txt` leaves `%LocalAppData%\Smithbox` and the game's folder as they were | the mode without a window |
| G40 | Param Editor, in Elden Ring, Dark Souls II (groups of params) and Armored Core VI (a field at an offset): names under fields, Ctrl+click and Ctrl+Shift+click, the menu of a value | all links between params |
| G41 | Texts after row names, "Go to Text", and a search for a weapon by its text | which item file the game really uses |
| G42 | The graphs of `CalcCorrectGraph` (Elden Ring) and `EquipParamFcs` (Armored Core VI), and their export. The second differs from C# on purpose | param graphs |
| G43 | The colours of `PhantomParam`, with one undo step; "Show in the file manager" on a value that names a file, in an unpacked game | param fields |
| G44 | How long "Search for References" takes on a row that is used a lot, such as an effect | nothing; it tells whether the search has to be made faster |
| G45 | A character, an object, a part and a map piece, saved without edits, still load in the game | Model Editor |
| G46 | A Demon's Souls model has the same bytes when saved without edits, and loads after a material was renamed | Model Editor for that game |
| G47 | The collisions beside models are read, above all those of Dark Souls II, and real binders have the names and layouts of the made-up ones | Model Editor |
| G48 | Once an editor shows the tools, without EAC: Reload World, Quit Out and reloading characters in Elden Ring, Nightreign, Armored Core VI, Sekiro and Dark Souls III. The table is in `packages/core-game-link.md` | every tool that changes the running game |
| G49 | Reload World at the title screen, close Smithbox at once, then load a save: the game neither quits nor loads by itself | the same |
| G50 | One file of each kind in `packages/core-game-read.md`, saved without a change: the Game File Check window stays closed | every save of every editor: a wrong rule holds good files back |
| G51 | A Dark Souls III project with "Param Save Compression" on "ZSTD [ER:SOTE]": saving a param opens the Game File Check window, and the file stays as it was until Save Anyway. With the setting "Check Saved Files for Game Problems" off it saves | the same |
| G52 | The sides of a cube map of Bloodborne, Dark Souls III or Sekiro fit together, also in its smaller levels. Can be tried once textures can be seen | reflections in the 3D view |
| G53 | GPARAM: `SMITHBOX_GAME_DATA=<game_data.txt> cargo test --release -p ed-gparam --test gparam_core -- --ignored --nocapture installed` | GPARAM Editor |
| G54 | Talk scripts: `SMITHBOX_GAME_DATA=<game_data.txt> cargo test --release -p ed-esd --test esd_core_whole -- --ignored --nocapture installed` | ESD Editor, links to talk scripts |
| G55 | Event scripts: `SMITHBOX_GAME_DATA=<game_data.txt> cargo test --release -p ed-emevd --test emevd_core -- --ignored --nocapture installed` | EMEVD Editor |
| G56 | With their pages: a project whose GPARAM, talk scripts or event scripts were saved here opens in the C# program with the same change and comments, and the game shows it. The games to try are in `handover/` | every save of these files |
| G57 | With the Projectile Editor's page: one bullet and one spell of each game beside the C# program have the same tracks, hits and times. Dark Souls III differs on purpose | Projectile Editor |
| G58 | With the first Map Editor window: an object and a light changed in a map of each game, saved, open in the C# program | everything that edits maps |
| G59 | Dark Souls II: after changing one light, only the file with that light changes. C# writes the lights of all matching files into each | saving lights of that game |
| G60 | Elden Ring, Tools > Search, field value 0 in all params: how long it takes, Cancel, scrolling the results | the search in one thread, the limit of 100,000 results |
| G61 | All params of a real mod exported to a folder and imported again: 0 cells affected, 0 rows added. The same for `ThrustersLocomotionParam_PC` of Armored Core VI | every CSV import |
| G62 | A report against another project, also one with another regulation version. The program's row names imported for a project with names of its own, with and without "Replace Empty Names Only", then undone | comparison, row names |
| G63 | Nightreign, `ItemTableParam`: Tables lists the groups, Rows shows only the chosen one, and its chances add up to about 100 %. Rename a group (Alt+click), save, and compare the project's `Param Table Names/English/ItemTableParam.json` with one written by the C# program. Closing without saving asks. Undo of a deleted group brings it back | table groups |
| G64 | An edited navmesh of Demon's Souls or Dark Souls (NVM, MCP, MCG) and of Dark Souls II (NGP) opens in the C# program, and characters walk on it. One generated from a real map's collision looks like that of the C# program | Navigation tool, once it has pages |
| G65 | Sounds of each game play and export as in the C# program (FMOD: Dark Souls to Sekiro, Wwise: Elden Ring and later) | Sound Editor |
| G66 | A part that others refer to, renamed: the map loads in the game | every rename in maps |
| G72 | With the first Map Editor window: an object with a community name, in a group of the user, renamed. After a save both files in `.smithbox/MSB` have the new name; after closing the map without saving they have the old one | renames in maps |
| G67 | Time acts, once there is their window: events of a character deleted and changed, all undone, saved: nothing is marked as changed against the game. A mass edit over a whole character shows in the game. A search of all sources of Elden Ring for an event type: how long it takes | Time Act Editor |
| G68 | AI scripts of Dark Souls III and later show as text, and the same ones as in the C# program are marked incomplete. The `action/script/*.hks` files of Elden Ring, Nightreign and Dark Souls III give the same text; no real one was available, so that is the least proven part. An agent with game files can compare both programs over all scripts without an editor | Lua Editor, Havok scripts, battle simulation |
| G69 | With the first effect window: all effects of each game are listed with the names and binders of the C# program. One that was changed and saved shows only that change, also in Dark Souls II, which has tables beside them. Deleted, saved, restored, saved: its record is in the tables again | every save of effects |
| G70 | An effect of each game plays as in the C# program and the game | effect preview |
| G71 | With the first Havok or Behavior window: a behavior file, a character file and a clip of each game, changed and saved, load in the game; the same for split binders, and for a `.behbnd` of Armored Core VI | everything about Havok files |
| G73 | Behavior Editor, the behavior of c0000 of Elden Ring: how long it takes to open, to search the outline and to list the uses of an event. The animations that are marked as missing are the same as in the C# program | the views of a behavior |
| G74 | Behavior Editor, a character of Elden Ring: "New Action" with an animation of its own, saved, and the event fired by its script in the game. "Register in Behavior" in the Time Act Editor for a few animations. A state machine copied from one character and pasted into another | the actions on a behavior |
| G75 | Behavior Editor, c0000 of Elden Ring: how long its scripts take to appear, and a check of c0000.hks passes. A script that was changed and saved, which the game loads | the scripts of a behavior |
| G76 | Behavior Editor, c0000 of Elden Ring: an Ash of War template applied and saved, whose animations play in the game. Mass Edit of the speed of some clips, and Problems on all files of the project | the tools for behaviors |

### With the real Oodle library

| # | What to try | Rests on it |
|---|---|---|
| O1 | Elden Ring, Sekiro, Armored Core VI and Nightreign open: Kraken is read | all editors for these games |
| O2 | The same games accept a saved file: Kraken is written | all saves for these games |
| O3 | A map of Armored Core VI can be saved. Without the library that fails with a message and writes nothing | saving any map of that game |
| O4 | Text files of Elden Ring, Sekiro, Armored Core VI and Nightreign are read and written | texts of these games |
| O5 | An upgraded regulation, and the design file of Armored Core VI, are accepted by the games | param upgrader, AC Assembly |
| O6 | A model in a file with Kraken compression opens and saves | Model Editor for the newer games |
| O7 | GPARAM, event scripts, talk scripts, effects, Havok files and maps of Elden Ring, Sekiro, Armored Core VI and Nightreign open and save | the editors of these files |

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
| When a binder is written only in part, all its models stay marked as unsaved. A reload that ends between a save's write and its note has the same effect; the contents are right | sb-edit |
| When the check for unsaved changes fails at exit, the program asks before it closes; C# closes. **For the maintainer to confirm** | core-shell-ui |
| The tooltips of Save All and Cancel in that question are missing | core-ui-kit |
| The Edit dialog of a row makes two undo steps when both ID and name change | param-ui-shell-lists |
| Selected rows that a search hides stay selected, so Delete removes them too, as in C#. The row menu shows the count | param-ui-shell-lists |
| Settings that have a page but no effect yet: project load log, fonts, Scale by DPI, locking the panels, the search field's minimise button and fixed width, title headers | core-app-host, core-ui-kit, core-shell-ui |
| Settings of the lists without effect yet: row name wrapping (on by default in C#), compact mode, table borders. Vanilla Highlight off affects the lists but not the fields | param-ui-shell-lists, param-ui-fields |
| The tooltip mode "Click on the Icon" and the Information part of the field menu are missing | param-ui-fields |
| The row name tool's page doesn't offer names from referenced rows and texts; the command `param/references/take-names` is there | param-data-transfer |
| `vgmstream-cli.exe`, which decodes sounds, isn't in the repository (`*.exe` is ignored by git), so a build made from git can't play or export sounds. The maintainer has to add it (vgmstream r2168) | sound pages, release |
| A `doc-changed` that comes while the first request for a newly selected object is on its way may be dropped, and a link then stays at "---". Found by reading `ui/src/lib/api/resource.svelte.ts` | core-app-host |
| A save that begins and ends while the params or texts are being read goes unnoticed, and the old contents would be shown as saved. Found by reading `ed-param` `bank/loading.rs` and `ed-text` `text_core/loading.rs`; `ed-model` (`read_then`) has the way to do it | param-bank, script-text-core |
| The npm package `codemirror` is no longer imported and can go | core-code-editor |
| `modifiedfilter` and `fmg` don't work inside a mass edit | param-mass-edit-engine |
| The question on first opening a project whether to import row names is asked nowhere | core-project-ui, param-data-transfer |
| `loading_again_starts_over` in `ed-tae` failed once on a busy machine: each source was there twice. Perhaps a race between two loads of a project; nobody has looked into it | script-tae-data |
| `core-metadata-ui.spec.ts` failed twice at line 140, a new alias saved under its old name. Not seen again since #63, which may be the cure | core-metadata-ui |
