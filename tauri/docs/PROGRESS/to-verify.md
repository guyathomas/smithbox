# To verify by the maintainer

These checks can follow integration. The [progress record](../PROGRESS.md) lists the comparisons with C# on synthetic data and the Linux tests for each area. "Rests on it" is
what would have to change if the check fails. Each pull request adds its own lines.

## On Windows, with the program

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
| W13 | Run [Smithbox-Frame-Speed](../../packaging/README.md#measuring-viewport-performance) on physical hardware with DX12, Vulkan or Metal. Enter the C# median input delay for the same machine if known. Keep the desktop window visible and focused to the end. Check that “Many textures in one draw” says “right” and keep `Smithbox-Frame-Speed.txt`. | The [viewport targets](../map-renderer.md) are at least 45 fps at 1080p and at most 35 ms of extra delay. A valid failure on a platform calls for a native surface there. Software rendering and external browsers cannot settle this. |
| W14 | Param patches of the C# program show up in the list, and those exported here can be imported there; both use the same folder | patches |
| W15 | In AC Assembly, dragging in the colour picker changes the swatches at once, and one undo takes the whole drag back | AC Assembly, later colour fields |
| W16 | With the first viewport: a click, Shift or Ctrl with a click, and a box with Alt select what they should | selecting in the Map, Model and Time Act Editor |
| W17 | With the first viewport: undo of a step that changes several objects puts everything back. On purpose different from C# where that gets it wrong, see [undo-order.md](../undo-order.md) | every combined step in those editors |
| W18 | Settings > System > MCP Server, turned on: the status says that it runs at `http://127.0.0.1:22730/mcp`, and the firewall doesn't ask. An assistant connects with "Copy Address", and one with "Copy Command Setup" | all MCP tools |
| W19 | A project whose params are older than the game: the menu bar says so in one line, and the line goes away after the upgrade | nothing |
| W20 | In `Smithbox-Frame-Speed`, drag with each mouse button after the run at 100% and a second display scale. Compare turning past screen edges with C#. In WebView2 and WKWebView, check that losing focus and switching windows release the pointer. In the Map Editor, also pause first-person mode and check the pointer is free. | renderer-presenter |
| W21 | In the first script editor, check that switching tabs, hiding the panel and Ctrl+S apply text. Switching programs and back leaves the edit open. Copy, cut and paste whole lines, including from the context menu. Try Find and Replace All with Regex (`.*`) on and Whole Word (`W`) off. On separate lines containing `ab`, `ba` and `a`, verify that `\Aa` matches the first and last lines and `a\z` the last two. Browsers without these anchors should report an invalid expression. | every script editor |
| W22 | A German keyboard: `{` with AltGr, then Enter at once. An input method such as Japanese, in a script and in a text field | script editors, Text Editor |
| W23 | Arabic game text with tags: caret, selection and wrapping | Text Editor |
| W24 | With the first timeline: drag with Alt and with the middle button; Alt+Tab during a drag takes it back; no window menu or scrolling starts. Sharp at a display scale of 125 % and 150 %. An animation with tens of thousands of keys pans and zooms smoothly | Time Act, Animation and Cutscene Editor |
| W25 | `cargo test -p sb-process -p ed-projectile` passes on Windows | the link to the running game; the Projectile Editor and casts in time acts |
| W26 | Typing in a CSV of nearly 2 MB in the import window stays fluid. A CSV saved by Excel as "CSV UTF-8" comes back without a change, except floats that Excel rounds; with a decimal comma in Windows the import says that the delimiter seems to be `;` | CSV import |
| W27 | Exporting to a folder while Excel has one of the files open lists that file as left out and writes the others | export to folders |
| W28 | A comparison report pasted into Notepad has proper line breaks. Rules of the Modified Filter made in the C# program give the same matches here, and the other way round | comparison, the shared rules file |
| W29 | A sound plays, pauses, seeks, loops and stops, also after the headphones were unplugged. Needs `vgmstream-cli.exe` in the folder `vgmstream` beside the program | Sound Editor |
| W30 | With the first viewport: drag objects with the arrows, squares, rings and cubes, also with Ctrl for the grid and the steps, and also a grid. It feels as in the C# program | moving things in the Map and Model Editor and in every tool with handles |
| W31 | In a running game without anti-cheat: a changed param value shows after Reload Selected Param; an item, a weapon with an Ash of War, a Nightreign relic with chosen effects and a SpEffect reach the player. Steps in [param-reloader](../packages/param-reloader.md) | the Param Reloader, later the reloaders of texts, GPARAM and effects |
| W32 | A cutscene of an installed game opens. After Set Length, a new actor or camera keys it is saved, and plays in the game | Cutscene Editor |
| W33 | The GPARAM Editor with an installed game: names and descriptions are there, a value and a colour can be edited, duplicated, deleted and undone, and what was saved shows in the game. Copy As makes a file that the C# program opens | GPARAM Editor |
| W34 | The Text Editor with an installed game: a name with its summary and description is changed, duplicated, deleted and undone, and what was saved shows in the game. "Go to Text" from a param row opens the right entry | Text Editor |
| W35 | The tools of the Text Editor with an installed game: search and replace, an export that the C# program imports and the other way round, Language Sync to another language. Steps in [script-text-tools](../packages/script-text-tools.md) | Text Editor tools |
| W36 | The text merge with an installed game: a mod folder and another project, with the numbers that the C# program shows for them. Steps in [script-text-merge](../packages/script-text-merge.md) | Text merge |
| W37 | The Event Flags tool of the Param Editor beside a running game without anti-cheat: flags that change show up, and one that is changed there changes in the game. Steps in [core-event-flags](../packages/core-event-flags.md) | the event flags in every editor |
| W38 | The EMEVD Editor's tools and Code window with an installed game: a script is edited, undone and saved, a template inserted, a flag found and replaced. Steps in [script-emevd-code-tools](../packages/script-emevd-code-tools.md) | EMEVD Editor tools |
| W39 | The ESD Editor with an installed game: a talk script as blocks, a value, a test and a new state edited, undone and saved, and the game runs it. Steps in [script-esd-ui](../packages/script-esd-ui.md) | ESD Editor |
| W40 | The Code window of the ESD Editor with an installed game: large scripts, an edit applied, saved, opened in the C# program and run. Steps in [script-esd-code](../packages/script-esd-code.md) | ESD Editor |
| W41 | The lists of the Time Act Editor with an installed game: finding all sources, a duplicated time act with its animation files, imports and exports, and the question before a save. Steps in [script-tae-ui-lists](../packages/script-tae-ui-lists.md) | Time Act Editor |
| W42 | The events of an animation: the same rows, colours and values as in the C# program, dragging, editing, and links to params and effects. Steps in [script-tae-ui-timeline](../packages/script-tae-ui-timeline.md) | Time Act Editor |
| W43 | Mass Edit of time acts over all sources of an installed game: how long finding and planning take, and one undo for all of it. Steps in [script-tae-massedit-ui](../packages/script-tae-massedit-ui.md) | Time Act Editor |
| W44 | The Lua Editor with an installed game: the list, a script as text, an edit saved as text and compiled, a copied goal, and how long the first Global Search takes. Steps in [script-lua-editor](../packages/script-lua-editor.md) | Lua Editor |
| W45 | On a scratch project, merge two patches with a shared row, resolve one conflicting field and leave another unchanged. Undo and redo, export a regulation to a new file, and verify the original files still open unchanged. Replace the output while an overwrite prompt is open and check that confirmation keeps the replacement. Try exporting over either input and verify that both are protected. | [Param merge](../packages/param-merge.md) |
| W46 | Merge two edits to the same value, review a conflict, save the chosen value to the project and reopen it. Confirm both input files are unchanged. Before another save, remove the selected member but leave a text file with the same stem. Check that the text file is untouched and the GPARAM remains unsaved. | [GPARAM merge](../packages/script-gparam-merge.md) |
| W47 | On copies of two material binders, review a changed entry and a new entry. Check an undo and a redo, save and reopen the modified binder, and compare the untouched entries. Add a duplicate of an untouched member from another program before saving. Verify both copies survive. Repeat with a duplicate of the edited member and check the conflict. | [Material merge](../packages/visual-material-merge.md) |
| W48 | Merge two scripts with overlapping event IDs. Verify call and jump targets, review the conflicts, undo and redo, then reopen the result. During another save, alter that event file or duplicate its name in the regulation outside Smithbox. Check the conflict leaves the external changes intact and the edit pending. | [Event scripts merge](../packages/script-emevd-merge.md) |
| W49 | Merge a talk binder that changes a state machine and a talk list. Confirm duplicate IDs are reported, undo the choice, then save and reopen. Add another script to the project copy outside Smithbox before saving. Check the conflict, restore the expected script set and retry. Confirm that unrelated files in the binder still match the current disk copy. | [Talk scripts merge](../packages/script-esd-merge.md) |
| W50 | Merge animation and event changes in a copied archive. Check event parameters and group references before and after undo, save and reopen. Change one source outside Smithbox before saving edits in two binders. Check the other binder saves, then restore the first and retry. | [Time acts merge](../packages/script-tae-merge.md) |
| W51 | Review competing edits to an effect and an added resource. Verify resource names, undo the merge and check that untouched entries are unchanged on disk. Have another program add a resource with the same name in a different folder before saving. Confirm the new file is preserved and the pending merge can be retried. | [Effects merge](../packages/visual-fx-merge.md) |
| W52 | Merge two behavior graphs with matching state and variable IDs. Check remapped transitions and variable references and verify the saved copy reopens. Replace the loaded graph outside Smithbox before saving, then refresh the binder. Check the external graph survives the conflict. Restore the original, save and undo. | [Behavior merge](../packages/havok-behavior-merge.md) |
| W53 | Merge two project copies to a new folder. Resolve competing edits, inspect the report and open the output. Verify both input folders remain unchanged. During another merge, change or remove a file in the staging folder. Verify that no incomplete folder is published and your own changes survive. | [Full mods merge](../packages/param-merge-full-mod.md) |
| W54 | In a fresh project with built-in row names, accept the prompt, verify it stays closed after reopening, then try Skip in a second project. Change the ID and name together and undo once. Jump to a filtered or collapsed field from Search, and try both selector menus of a Modified Filter rule. | Param Editor |
| W55 | Right-click a Param field name and value. Check its description, type and range. Copy its internal name. Compare the help icon and hover modes, toggle Vanilla Highlight, wrap long row names, and switch compact mode and table borders. | Param Editor |
| W56 | On a clean installation of Windows, Linux and Apple silicon macOS, open the extracted portable build, verify assets, play and export sound and connect an MCP client. With a newer matching .sbpackage, check side-by-side installation and access to projects and settings. Check quarantine and signing on macOS. | [Portable builds](../../packaging/README.md) |
| W57 | Turn on the project load log and open a large project. Check project_load_log.txt beside the executable or in the application data folder, including a failed editor and memory samples. Turn the option off and confirm later loads add nothing. | Project diagnostics |
| W58 | Enable Soapstone in a test workspace. With a compatible client, read a parameter, navigate to a row, edit and undo. Turn the service off and confirm that the client disconnects. | Soapstone |
| W59 | Switch between monitors with different scale factors. Check the DPI toggle, custom and bundled fonts, panel locking and headers, fixed and expanding searches, and the tooltips on the unsaved changes prompt. | Preferences |
| W60 | In a scratch project, check original and edited files from each of the five game file tools. Check a missing original, a changed entry and a saved Scaleform movie. Verify checks leave the file, undo history and selection alone. | File checks |
| W61 | Review the same project copy in both Release tabs. Try a custom root folder, exclusions and an existing archive. Cancel a replacement, verify the old ZIP and then extract the new release. Select a different, closed project with a single click and check its name, input files and destination before creating its ZIP. | [Project Release](../packages/core-project-release.md) |
| W62 | Open two Param views. Put a param under two categories, change its English label, save a pin group and reopen the project. Check both headings, the other translations and the saved pins. | Param organization |
| W63 | Select different rows in two Param views. Filter on the selection through a semijoin, then switch the selection and check Select All. Try dragging a selection to the other view. Only a drop in the source list should reorder rows. | Param searches and row moves |
| W64 | Open two effects with similarly named nodes. Drag one node onto a parent in the same tree, undo, then try the other tree and switch effects mid-drag. Only the first drop should change a parent. | FX tree |
| W65 | In a disposable installation folder, cancel during extraction, then retry and add an unrelated text file to the staging folder while extraction is running. Check that no incomplete version appears and that the extra file stays in place. | Installer |
| W66 | On macOS, enable backups and edit a copy of an old animation binder. Undo, redo and export. Reopen the binder and check the original bytes and modification time in `.prev` and the dated backup. The automated test also forces a held export before retrying. | Project saves |
| W67 | On Windows, save an animation preset and export a Param delta patch. Compare both files with C# and check for CRLF line endings. On Linux and macOS the same files should use LF. | JSON files |
| W68 | Run the Animation viewport test with Vulkan validation enabled. After the final frame the test should release the viewport and the process should exit successfully. | Editor viewport tests |
| W69 | On Windows NTFS, move a copied project file aside and immediately save it again. Reopen it and check the original copy. Repeat with a pair of files. Verify that a competing replacement survives undo and recovery. | Saves and recovery |
| W70 | Save an ESD flag, undo, save and merge the first copy. Check Scale Character in the Model root menu and Show in Outline in Behavior. Resolve a mod conflict, change the output folder and check the path. | Editor tools |
| W71 | Make a map variant and switch to it. Check the selected model and success message. Switch back and undo. | Variants |

## With real game files, for each game you have

For a save and reopen check, set `SMITHBOX_GAME_DATA` to the path of a text file outside
version control. A relative list path starts at the repository root. Use one installation
per line, for example `DS3: "D:\Games\Dark Souls III\Game"`. The Rust tests also accept
`DS3=D:\Games\Dark Souls III\Game`. Use absolute game folders. Missing installations
and unsupported games are skipped with a message. An explicit run needs at least one
compatible folder and must save files into a fresh temporary project.

From `tauri`, for a game such as DS3 that uses all five editors, run

```sh
cargo test --locked --release -p ed-param -p ed-text -p ed-gparam -p ed-emevd -p ed-esd --test param_bank --test text_core --test gparam_core --test emevd_core --test esd_core_whole -- --ignored --exact installed_games_survive_a_save --nocapture
```

For one editor, keep just its `-p` and `--test` pair in the same order. Check the printed
counts for each game. The in-game checks and comparison with C# still follow.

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
| G13 | Sound banks, event projects and Wwise banks of each game open and list the same sounds and events as the C# program. Steps in [script-sound-ui](../packages/script-sound-ui.md) | Sound Editor, sound links in params and time acts |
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
| G51 | In a disposable Dark Souls III project whose source Data0.bdt already uses ZSTD, save a param with Default compression. Game File Check holds the write until Save Anyway. With "Check Saved Files for Game Problems" off it saves. See the [test fixture](../packages/core-game-read.md). | the same |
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
| G77 | Behavior Editor, the Graph window: c0000 of Elden Ring, whose largest state machines are shown without a pause; a transition made by dragging to another state, saved, which the game takes. The same with a file of Armored Core VI | the graphs of state machines |
| G78 | Animation Editor: a character of Elden Ring with thousands of clips opens; a clip made slower with "Retime Time Act Events", saved in both editors and baked, plays in the game with its events in the right places; a copy under a new ID with its time act entry and "Register in Behavior" plays, too | the lists and the Clip tool |
| G79 | Animation Editor, a clip of a character of Elden Ring: the events under the keys are those of the Time Act Editor; a foot planted over the contacts that "Find Contacts" shows, and an arm keyed with the Bones tool, saved and baked, look right in the game. The timeline stays quick with "Bone Rows" and "Curves" on in a long clip | the keys of bones |
| G80 | Animation Editor, two characters of Elden Ring: a clip of one retargeted onto the other, saved, looks right in the game; its bone map set in the C# program is there, and the other way round. Clips of an installed game that no project is made for can be a source. A pose saved in one program is in the library of the other | layers, retargeting, the pose library |
| G81 | Animation Editor, FBX tool: a clip with "Include Mesh" opens in Blender with the character standing the right way round. Changed there, exported again and imported, it plays in the game as in Blender. c0000 comes with a bare body | the FBX tool |
| G82 | The File Browser lists the files of a game. Binders, textures and texts of them show what is in them, Find in Binders finds an entry in `/chr`, and an exported file opens in other tools. Unpack a small folder to an empty place, delete it again, and see that nothing else is gone | core-file-browser |
| G83 | Param Editor, Row Names, Generate: "All Params" of a game with its files finds names for attacks, bullets, item lots and NPCs that make sense, in a time that is bearable. Apply, look at a few rows, and undo | param-row-name-generator |
| G84 | Param Editor: a bonfire, a boss area and an item lot of a map have a button that shows the right object in the Map Editor, and an asset row one that opens its model. Nightreign: a site of LotResultSmallBaseAndSpot names the right attach point and base, Scan Maps finds the objects of a RandomAppearParam row, and a cloned pattern has all rows of the first | param-map-links |
| G85 | Map Editor: a map loads from its menu, a large one in a time that is bearable, and Map Contents lists the same objects as the C#. Pins and filters made in the C# are there. Duplicate, move and delete a few objects, undo, save, and the map still loads in the game. The save check names what a deleted object leaves behind | map-shell-ui, map-list-ui, map-content-ui |
| G86 | Map Editor, Properties: enemies, assets, regions and events show the same fields and names as in the C#. A rename with "Update references when renaming" on reaches treasures and groups. Compare with Vanilla shows a changed field. Save, and the map loads in the game | map-properties-ui |
| G87 | Map Editor, Map Data: the counts of a large map are those of the C#. The table scrolls and sorts without a long wait. Issues, Uses and the overview look right. Chosen columns are still there after a restart | map-data-ui |
| G88 | Map Editor, Search and Mass Edit: a search in all maps of a game ends in a bearable time and Cancel stops it soon. After a mass edit of maps that are not loaded, the game loads them and shows the change | maptools-query-massedit |
| G89 | Map Editor: a selection group made here is there in the C# program and the other way round (`.smithbox/MSB/Map Groups.json`). In Armored Core VI, right-click the map in Map Contents, Rename Map Objects: the names fit the objects of a map that was not edited | maptools-actions-selection |
| G90 | Map Editor, tool Map Lists: a load list, an entry file list and (Armored Core VI) the part token lists look as in the C# program, and saving one without a change leaves the file as it was. Armored Core VI, tool AI Thread Info: with the maps of a mission loaded, "Make Rows from Maps" gives the rows that the game's file has, but for those of enemies that appear later | maptools-list-files |
| G91 | Map Editor, tool Map Extraction: a few selected map pieces and assets, exported and opened in Blender, are placed as in the game and have their textures | maptools-obj-export |
| G92 | Map Editor, tool Transfer, in Dark Souls III, Sekiro or Bloodborne: map pieces and objects of another area, transferred with their textures, are there in the game and look as they did | maptools-asset-transfer |
| G93 | Map Editor, View > Map Information, in Elden Ring and Nightreign: the image of the world map appears quickly and sharp when enlarged, a right-click offers the maps that are there, and in Elden Ring a painted weather is there in the game after saving | maptools-world-map |
| G94 | Model Editor or Map Editor, render mode Game: edges are smooth after about a second without a movement, corners are darker, glossy floors reflect what is near, and nothing drags behind while the camera moves. The settings for exposure, curve and bloom of the viewport change the picture, and the computer comes to rest when nothing moves and material animation is off | renderer-post-tonemap, renderer-post-screenspace |
| G95 | The Model Editor shows a character of each game with its textures, bones and dummies as the C# program does; dragging a mesh, a bone and a dummy of a big character is smooth, and undo puts them back | the 3D view of the Model Editor |
| G96 | The Map Editor shows a map of each game as the C# program does: models, textures, collision, regions and lights; a large map of Elden Ring stays smooth while objects are dragged; edited collision is drawn at once | the 3D view of the Map Editor |
| G97 | In the Map Editor, grass (Elden Ring, Sekiro), walls and ledges (Sekiro) and fog in boxes (Elden Ring) are where the C# program has them; types of regions can be hidden | what the 3D view shows beside the objects |
| G98 | In Game mode, maps in the Map Editor are lit as in the C# program: sun, exposure and fog by time of day and weather; light volumes (Elden Ring, Nightreign, Armored Core VI); probes and lightmaps (Bloodborne); parts with their own light (Demon's Souls) | the lighting of maps |
| G99 | The tool "Viewport Rendering" of the Map Editor and the Model Editor: another GPARAM, weather or time of day changes the picture at once; its tables have the same values as in the C# program; in Game mode the Model Editor's models stand in the light of the map that is chosen there (Elden Ring: Stormveil Castle) | the tool for the look of the 3D view |

[Additional editor checks](editor-checks.md) cover G100 onward, including the Map and Model Editors, playback and external clients.

## With the real Oodle library

| # | What to try | Rests on it |
|---|---|---|
| O1 | Elden Ring, Sekiro, Armored Core VI and Nightreign open: Kraken is read | all editors for these games |
| O2 | The same games accept a saved file: Kraken is written | all saves for these games |
| O3 | A map of Armored Core VI can be saved. Without the library that fails with a message and writes nothing | saving any map of that game |
| O4 | Text files of Elden Ring, Sekiro, Armored Core VI and Nightreign are read and written | texts of these games |
| O5 | An upgraded regulation, and the design file of Armored Core VI, are accepted by the games | param upgrader, AC Assembly |
| O6 | A model in a file with Kraken compression opens and saves | Model Editor for the newer games |
| O7 | GPARAM, event scripts, talk scripts, effects, Havok files and maps of Elden Ring, Sekiro, Armored Core VI and Nightreign open and save | the editors of these files |
