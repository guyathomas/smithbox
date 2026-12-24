# Wave 1: foundation and Param Editor

What each package of wave 1 does, owns and exports, so that agents can work side by side after `arch-scaffold`. The rules are in
[architecture.md](architecture.md) and its parts (§ numbers below); what the C# does is in the maps named per package.

**Goal: a Windows build the maintainer can run with real game files.** He can create or open a project, load the params of any
supported game, search and select rows, edit fields, add, duplicate, delete and move rows, undo and redo, and save. The C# program
opens the result, and the game accepts it.

Games: DES, DS1, DS1R, DS2, DS2S, BB, DS3, SDT, ER, AC6, NR, DB_NT, DB.

**Not in this wave**, and what the user sees instead:

| Missing | Until then |
|---|---|
| References, icons, graphs and colour pickers beside a value (param-references, wave 3) | the plain value; enums and booleans are there |
| Table params, mass edit, finders, CSV, delta patches, upgrade, merge, reload in the game (wave 3 and 6) | not shown. Table params are ordinary rows |
| Settings and shortcut pages (core-preferences-ui, wave 2) | settings made in the C# program apply |
| Row names from FMGs (`TextLookup`) | the row's own name |
| Checking a file the way the game reads it (core-game-read-formats, wave 2) | saves aren't checked; `.prev` is kept |
| Release, Aliases, Enums and Tools tabs of the Project Editor | not shown |

## Order

```
arch-scaffold
├ core-vfs ─────┬ core-project-model ┬ core-app-host ─ core-shell-ui ─ core-project-ui
├ core-settings ┴ core-save-undo ────┘                      │
│                                    ├ core-props ──────────┼─ param-ui-fields
└ core-ui-kit                        └ param-assets ─ param-bank ─ param-edit-core ─ param-search-engine ─ param-ui-shell-lists
```

Exact dependencies: `packages.tsv`. An interface half may start against the mock as soon as the commands it calls are committed
by their package, so param-ui-shell-lists, param-ui-fields and core-project-ui needn't wait for the logic behind them. At most
three agents build at once (§12).

## arch-scaffold

Written. It is what two or more packages of this wave share, and nothing that belongs to only one. Start from the doc comments of
`sb-contract` and from `headless/src/demo.rs`, `ui/src/e2e/RoundTrip.svelte` and its test, which show each kind of command from both sides.

**Crates**, each with its modules, an empty `register` per module and its `Cargo.toml`: `sb-contract`, `sb-settings` (`settings`),
`sb-project` (`vfs`, `project_model`), `sb-edit` (`save_undo`), `sb-core` (`app_host`, `props`), `ed-param` (`assets`, `bank`, `edit_core`,
`search_engine`, `ui_shell_lists`, `ui_fields`), `ed-project` (`project_ui`), `app` and `headless` (in `tauri/`, not `tauri/crates/`). All
third-party crates of §2 but those of later waves. `sb-fields` comes with map-msb-core, so that is merged first.

**`sb-contract`**, complete, with tests:

| File | Content |
|---|---|
| `error.rs` | `AppError`, `ErrorCode`, `Result`; from `sb_io::Error`, `io::Error`, `FieldError` |
| `host.rs` | `Host`, `App`, `Project`, `Parts`, `Part`, `Shared`, `ProjectId`, id blocks (§4.1, §4.6) |
| `registry.rs` | `Registry` with all six kinds of handler, `call`, bindings per module and `assert_bindings(module)` (§4.2, §4.3) |
| `task.rs` | `TaskContext`: `read`, `edit`, `app`, `progress`, cancelling (§4.7) |
| `event.rs` | `Event`, the queue inside a project or app, `EventSink` |
| `editor.rs` | `Editor`, `Availability`, `UnsavedFile`, `SaveScope`, `SaveReport` (§4.4) |
| `edit.rs` | `Action`, `Changes`, `ChangedIds`, `Reveal`, `HistoryId`, `StepId`, `DocId`, `Description` (§5) |
| `props.rs` | `PropertyProvider`, `Decorator`, `Target`, `PropertyRow`, `Cell`, `Widget`, `Decoration`, `PropertyEdit` (§8) |
| `game.rs` | `ProjectType` with the C# numbers and folder names (`GetGameDirectory`), `Descriptor` with unknown keys kept (map-core §4.1) |
| `list.rs` | `ListSource`, `ListId`, `ListWindow`, `ListRow` with formatted cells and a vanilla state, and the commands `list/*` (§4.5) |
| `services/*.rs` | the traits of §2, one file each; `platform.rs` also has the commands `platform/*` |

`task.rs` has the commands `task/*`. These three groups are here because the kit, `lib/api` and several packages call them.

**`ui/`**: package.json with every version of §3, lockfile, Vite, svelte-check, prettier, vitest browser mode, Playwright, an empty shell page,
and `lib/api`: `useProject` with `call`, `bytes` and `startTask`, `callApp`, `startAppTask`, `onEvent`, `resource`, the Tauri and HTTP transports,
`mockBackend`, and `platform` (`pickFile`, `pickFiles`, `pickFolder`, `pickSavePath`, `openFolder`, `openLink`, `confirm`), which wraps the
`platform/*` commands.

**`app`**: the window made in Rust with the settings of §3 and §9, the commands `call`, `bytes` and `events`, tauri-plugin-dialog. **`headless`**: the
registry over HTTP and Server-Sent Events on 127.0.0.1, serving `ui/dist`.

**CI** in `.github/workflows/tauri.yml`: a job for the UI (check, prettier, vitest, build), and a Windows job that builds `app` in release
mode and uploads a folder `Smithbox-Tauri`: the program and the assets it reads (`PARAM`, `Aliases`, `File Dictionaries`, `UXM Dictionaries`,
`Localization`, `Themes`, `Fonts`, `Game Link`, `Character Reloader`). That download is how the maintainer runs it. The Linux job installs WebKitGTK before it lints the
workspace; the macOS check leaves out `app`.

**Done when** one query, edit, task and app command of a test module go from a Svelte test component through the mock and through
`headless`, with generated bindings, and the Windows job produces a program that shows the empty shell.

## core-vfs

`sb-project/src/vfs`. map-core §5, §9. C#: `src/Andre/Andre.IO/VFS`, `Andre.Core/Game.cs`, `ProjectVFS.cs`, `ProjectFileStatus.cs`.

```rust
ProjectFiles::open(&descriptor, &OpenOptions { prefer_loose, dictionaries, text }, on_progress) -> Result<(ProjectFiles, Vec<Warning>)>
    // a bad archive is a warning; on_progress(done, count) -> Result stops it; a save that was cut off is finished first
files.fs() / files.vanilla() / files.project() / files.game_folder() / files.archives() -> &dyn FileSystem
trait FileSystem { try_read(&VfsPath) -> Result<Option<Arc<[u8]>>>; read (missing is an error); exists; list(folder) -> Result<Vec<Listed>>; source(&VfsPath) -> Option<Source> }
VfsPath::new("map/a.bin") -> Result<VfsPath>                          // refuses paths that leave the root; ignores case when compared
files.reserve(&[VfsPath]) -> Reservation                               // others wait until it is dropped
reservation.run(|| ..)                                                 // the save's own reads and writes go in here
files.write(&VfsPath, bytes, &WriteOptions { prev, backup }) -> Result<()>       // temporary file, .prev, .backup, rename, DES mirror
files.write_pair((&header, bytes), (&data, bytes), &WriteOptions) -> Result<()>  // both or neither
files.remove(&VfsPath) -> Result<Option<PathBuf>>                      // moves it to .backup/<time>_deleted
files.redirect_writes(folder)                                          // crash saves
files.before_write(hook)                                               // for core-game-read-formats
files.status(&VfsPath) -> VanillaStatus; status_against(path, vanilla); status_version()
```

`ProjectFiles` is cheap to clone, so a save takes one to its worker. `write` is in this package, not in core-save-undo, so that no
other code touches project files. Paths that leave the root are refused. A failed write leaves the old file.

Rules for those who save and read:

- Reserve all files of a save in one call, read and write them inside `reservation.run`, and **drop the reservation before `end_save` takes the
  project's lock**. A query that reads a file may hold that lock while it waits for the file, and neither would go on.
- A file that is there but can't be read is an error, never "missing". Don't fall back to the game's copy then.
- `text` gives the text of a key in the user's language. app-host passes one that asks `Localization`; `english()` is for tests.
- `WriteOptions` come from `Project_Enable_Backup_Saves` and `Project_Enable_Comprehensive_Backups`.

**Used by** core-project-model, core-save-undo, param-assets, param-bank, core-app-host.
**Tests**: archives made with `sb-containers`; order of the four sources; a failed rename leaves the old file; case on Linux.

## core-settings

`sb-settings/src/settings`. map-core §3. C#: `Application/{CFG,ConfigFiles,Startup}.cs`, `Application/Settings/*`, `Interface/{UI,Localization}.cs`, `Keybinds/*` but
`GUI`, `AppDataFolder.cs`.

```rust
pub mod json;                    // to_string(&T, Encoder::Default | Relaxed), from_str; update(text, &old, &new, encoder) puts changes into a file
pub struct Settings { pub interface: InterfaceSettings, pub param_editor: ParamEditorSettings, .. }    // shared value; fields have the C# names
pub struct Keybinds { pub keys, pub mouse }; pub struct Theme; pub struct Localization; pub struct Startup;    // shared values
localization.get("PARAM_ROWS"), .format(key, &[&count, &name])    // language, English, key; .NET {0} arguments
AppData::root(), configuration(), projects()                  // first v3 start copies the older folder, as in C#. SMITHBOX_APP_DATA: another folder
Assets::path("PARAM/ER/Defs")                                 // SMITHBOX_ASSETS, `Assets` beside the program, then src/Smithbox.Data/Assets
Assets::path("Tauri/Localization")                            // the rewrite's own: tauri/assets/Localization, unless the folder above has `Tauri`
load_all(&Shared); save_changed(&Shared) -> Result<()>        // load_from(&Shared, folder) for tests. Only changed keys, read again first
select_theme(&Shared, name), export_theme(..); select_language(&Shared, name)    // read files: in a task. The caller sends the event
Startup::load()                                               // only reads, for what comes before load_all
```

Settings are plain values: `shared.update::<Settings>(|s| ..)`, then send `settings-changed`. `save_changed` finds what changed, so the host calls it about once a
second and at the end, outside any command. `load_all` logs with `tracing`, so that is set up before. A setting that can't be read keeps its default
and stays in the file; C# gives up the whole file. Interface.json keeps the user's own colours while a theme is
selected; C# writes the theme over them. `Interface_Selected_Theme` alone doesn't load the theme: use `select_theme`.

Commands: `settings/get`, `settings/set` (keys and values, all or none), `settings/keybinds` (with `KeyboardEvent.code` and the text for menus), `settings/theme`,
`settings/localization` (the merged table; a missing text is its key). The settings, colours and bindings are Rust tables written by `parity-app/Generators/CoreSettings.cs`.
Run it again when the C# classes or texts change.
**Used by** everything. **Tests**: the C# writes each file, Rust reads it and writes the same bytes; unknown keys survive; a broken
file goes to `.bak`.

## core-ui-kit

`ui/src/lib/kit`. map-core-2 §13.6, §10 here. C#: `Interface/{GUI,Icons,InterfaceUtils,VanillaMarkers,FilterStrings,...}.cs`, `Common/{EditorFilters,ToolSections,EditorQuickBar,EditorTableUtils}.cs`.

| Component | For |
|---|---|
| `TextField`, `NumberField`, `TextArea` with `value`, `target`, `oncommit(text, target)`, `error`; `SearchField` with `onfilter` | all text entry (§10) |
| `Checkbox`, `Select`, `Combo` (with filter), `Button` (with a reason when disabled), `IconButton`, `ColorField` | |
| `VirtualList`: a list from `list/*`, fixed row height, selection, keyboard, type-ahead, a snippet per row; `Tree` over the same | rows, files |
| `Table` with resizable columns | fields |
| `Dialog`, `Confirm`, `Menu`, `ContextMenu`, `Tooltip`, `Tabs`, `Splitter`, `Toolbar`, `EmptyState`, `Progress`, `ErrorPanel` | |
| `drag` (pointer events), `VanillaMark`, `Alias`, `Icon` (Fork Awesome) | |
| `t(key, ...args)` and the theme's CSS variables | all text and colours |

Import from `$lib/kit`. The page calls `startKit()` once, before it shows anything; it gives back what couldn't be loaded.

- `target` is what a value belongs to. Every input gives it back as it was when typing, a list or a picker began: `Select` and `Combo` in
  `onselect(value, target)`, `Checkbox` in `onchange(checked, target)`, `ColorField` in `oncommit`, `onlive` and `oncancel(target)`.
- `oncommit` may return the promise of the command. Then the field shows its text until the new value is there, and a refusal under it.
  A failure that no field can show any more reaches the window's `unhandledrejection`: the shell has to log those.
- `NumberField` has `onstep(steps, target, 'live' | 'done' | 'cancel')` for `PropertyEdit::Step` and `live/cancel`.
- What acts on a click (buttons, ticks, tabs) keeps the pointer while it is pressed, so a press that leaves a field works also when the layout moves
  (`steady.ts`). It holds for the whole page; `drag` takes the pointer over.
- `finishEdits()` applies what is being typed: before a save by shortcut and before a panel closes. `isTextEntry(element)` and
  `isDialogOpen()` are for the shell's shortcuts. A list takes the keys it uses, with Ctrl+A, and stops them.
- `VirtualList` refreshes after `doc-changed` for one of its `docs`, after `view-changed` with `Filter`, and when `args` change; for any other
  `view-changed` it asks only for the rows again. So a list that depends on the selection in another one needs that in its `args`, or `outdated`.
- The contract has no command to open a branch: `ontoggle(row, open)` calls one of the editor's.
- More than the table: `Popup`, `MenuBar`, `HelpButton`, `Rows` (rows of one height that are in the page, such as the log), `confirm()`,
  `tooltip()`, `latest()`, and `fakeLists` in `kit/testing.ts` for component tests with lists.

The filter syntax itself (`|`, `+`, `!`) runs in Rust: `sb-core::filter`, written by core-props, because lists filter there.
**Used by** every interface package. **Tests**: the required cases of §10 in Chromium; keyboard use of list, menu and dialog. Also a page
`ui/gallery.html` that shows every component, for the maintainer to look at (the test build finds it).

## core-project-model

`sb-project/src/project_model`. map-core §4, §6, §7. C#: `ProjectFileLocator.cs` and its methods, `GameProfile.cs`, `EditorConditions.cs`, `ProjectData.cs` (aliases), `SteamUtils.cs`,
`FilePathUtils.cs`, lookups in `AliasHelper.cs`, `ModEngineHandler.cs`.

```rust
let descriptors = Descriptors::new();                   // keep one for the whole run: it writes only what changed since `load`
descriptors.load(&text) -> (Vec<Descriptor>, Vec<Warning>); descriptors.save(&Descriptor); descriptors.remove(guid)
descriptors.create(&template, &Settings, &text) -> (Descriptor, Vec<Warning>)     // gives it an id
new_descriptor() -> Descriptor; import_legacy(path) -> Result<Descriptor>         // templates for `create`

#[derive(Clone)]
pub struct ProjectModel { pub descriptor, pub files: ProjectFiles, pub locator: Locator, pub aliases: Aliases, pub profile: &'static GameProfile }  // a Part
ProjectModel::open(&Descriptor, &Settings, &text, |step: Step| Ok(())) -> Result<(ProjectModel, Vec<Warning>)>   // an error from the closure cancels it

locator.list(FileKind::Maps) -> &[FileEntry]; locator.find(&VfsPath) -> Option<&FileEntry>
locator.find_new(&files, &settings.project, &text) -> (Vec<FileEntry>, Vec<Warning>); locator.add(found) -> usize
aliases.name(AliasType::Characters, "c0000") -> Option<&str>; aliases.list(AliasType::Parts) -> &[AliasEntry]
available(editor, &Descriptor) -> Availability; supports(editor, project_type) -> bool       // EditorConditions.cs
detect_games() -> Vec<(ProjectType, PathBuf)>
validate(&Draft { descriptor, is_new, others }) -> Vec<Problem>         // Problem { field, is_warning, key, arguments }
find_backup_files(&Descriptor, &text) -> Result<BackupFiles>; delete_backup_files(&[BackupFile], &text) -> Vec<Warning>   // and the same for folders
me3::{is_supported, find_profile, create_profile, launch}; names::{culture_order, natural_order, to_file_name, ..}
```

- Nearly everything reads files, so call it in a task. `find_new` reads the project's folder: call it before `edit`, and `add` in it.
- `ProjectModel`, `Locator` and `Aliases` are cheap to clone. A clone doesn't see files that are added later.
- `locator.files()` has a file once for each archive it is in. `find` gives the copy in full detail.
- `Problem` has the key and arguments of its text, because the interface localizes it.
- `Aliases` doesn't keep unknown keys. core-metadata-ui has to read the file again before it saves, and must not save a type for which `is_protected` is true.
- Lists that the user sees are sorted with `names::culture_order`, the order of the C# program.
- Not here: `CommonData`, `ProjectEnums`, `ScriptDocs` (now `sb_core::script_docs`), `FormatInformation` (the packages that show them), and names for entities, treasures and players (map packages).

**Used by** core-app-host, param-assets, param-bank, core-project-ui. **Tests**: `ProjectFileLocator.golden.txt`, `EditorConditionsTests`, `GameProfileTests`; descriptors
byte for byte with C#. `PathBuilder` isn't here: renderer-locators has it.

## core-save-undo

`sb-edit/src/save_undo`. §5, §6; map-core §8, §9. C#: `UndoStack.cs`, `ActionManager.cs`, `CompoundAction.cs`, `EditState.cs`, `UndoEditState.cs`, `BackgroundSave.cs`, `CrashRecovery.cs`, `ProjectUtils.cs`.

```rust
use sb_edit::Edit;                               // the trait adds these to Project; it has a doc comment for each
execute(history, action) -> Result<Changes>; undo(history), redo(history) -> Result<Option<Changes>>; undo_to(history, step), redo_to(..)
live(history, action); take_back(); cancel_live(history); trial(|project| ..) -> Result<R>; group(history, description, |project| ..) -> Result<(R, Changes)>
push_done(history, action, changes); replace(&docs, |project| -> Result<Replaced::{AsSaved, Unsaved}>)
drop_touching(doc), count_touching(doc), keep_only(history, docs), take(history), restore(history, taken), forget(history), steps(history), docs_in_history()
open_doc(DocKey::new("param", "NpcParam"), UnsavedRule::{Differs, AnyEdit}) -> Result<DocId>; close_doc(doc)   // before its data goes
mark_unsaved(doc), update_unsaved(), check_version(doc, version), is_saving()
project.documents() -> &Documents                // find(&key), key(doc), version(doc), is_open(doc), is_unsaved(doc), unsaved(editor), of(editor)
pub struct IdMap;                                // id <-> own index (§4.6); IdBlocks<T>: which document a block of ids belongs to
Compound::new(description, actions); .actions()               // undoes the last one first
save(&TaskContext, |project| -> Result<Vec<PendingFile>>) -> Result<SaveReport>     // §6, steps 1 to 3
PendingFile::new(name, docs, paths, |files: &SaveFiles| ..), ::bytes(name, docs, path, data), ::failed(name, docs, error); .on_saved(|project| ..)
wait_for_saves(&TaskContext); recover(&host, Vec<Crashed { id, name }>) -> Vec<String>; is_recovering()
automatic_save(|| save) // marks a save that the user did not ask for, on this thread; is_automatic_save()
testing::assert_undo(&mut project, history, action, |project| snapshot) -> Reports
```

- Whoever opens a project puts its `ProjectFiles` into `project.parts` (a clone); `save` and `recover` take them from there.
- Call `take_back()` before building an action that keeps old values (`props/edit`, `props/live`).
- An action names every document it touched, and they must be open. An action never calls these methods; it uses the data directly.
- In `PendingFile::new`, `paths` has every file that is read or written, and the closure takes no lock of the project.
- `save` can only be called from a task, and not inside another `save`.
- The panic hook calls `recover` only for a panic outside a command (`in_command()`). It works on threads of its own and gives up after
  150 seconds, which it needs when the crashed thread still holds the project.

Commands: `edit/undo`, `edit/redo`, `edit/steps`, `live/cancel` with `{ editor, view }`; `edit/undo-to`, `edit/redo-to` with `{ editor, view, step }`. A history list
asks again after a `doc-changed` whose cause names its history, and after `view-changed` `History`. Undo and an edit send `files-changed` too.
**Used by** core-app-host, core-props, param-bank and every editor. **Tests**: `UndoStackTests` ported; each method of §5.2; a step over two
documents with one closed; an edit during a save; a live value during a save.

## core-app-host

`sb-core/src/app_host` and the start-up code of `app` and `headless`. map-core §2, §4.3, §9, §10. C#: `Smithbox.cs`, `ProjectOrchestrator.cs`, `ProjectEntry.cs`, `ProjectEditorHandler.cs`,
`EditorCommandQueue.cs`, `EditorFaults.cs`, `Logger/*` but GUI, `TaskManager.cs`, `Platforms`, `OodleSetup.cs`, `CrashLogFile.cs`.

- Start and end in the C# order, panic hook, log ring and file, crash recovery, autosave.
- `project/list`, `project/open { guid }` (an app task with the C# phases, gives the `ProjectId`), `project/select`, `project/close { project, discard? }`,
  `project/reload { project, discard? }` (gives the new id), `project/save-descriptor`, `project/remove { guid, discard? }`. Closing says `Refused` when something is
  unsaved and `discard` wasn't given. One project is opened or reloaded at a time.
- `project/editors`: the editors of an open project, each with its availability and `Loading`, `Loaded` or `Failed`. Ask again after `projects-changed`.
  `project/editor-shown { editor, view? }`: the page says which editor is shown; autosave saves that one.
- `project/navigate "param/select/new/NpcParam/100"`: calls `Editor::navigate`, then sends the event `navigate` for the page to show the editor.
- `files/unsaved` (of one project: `{ files, saving }`), `files/save { editor, scope }`, `files/save-all`; `log/lines { after? }`; `app/info`; `app/exit { discard? }`.
- `page/alive { visible }` every 2 s; `page/error { place, message, stack? }` writes a crash log; `page/layout` and `page/save-layout` keep the page's
  own text in `tauri-layout.json`. The commands `task/*` and `platform/*` are in `sb-contract` already.
- The event `close-requested`: the user wants to close the window. The page asks about unsaved files, then calls `app/exit`. It comes only if
  `page/alive` came within the last 6 s (70 s from a hidden page, whose timers are slow); otherwise boxes of the system ask. A page that says
  it is alive must answer this event, or the window can't be closed.
- The service `Platform` in `app`, and `testing::ScriptedPlatform` for tests. `headless --demo` has the latter, with `test/answer-dialogs` and `test/dialogs`,
  and keeps its data in a new folder; `--data <folder>` sets another one. Without `--demo`, `headless` uses the user's own data and has no dialogs.
- Oodle: `sb_containers::oodle::set_folder` points at the game folder with the lowest version, instead of copying the DLL.
- `app`: closing the window, the place of the window (`WindowPlacement.cs`), the watchdog of §6, the macOS menu of §3.

For other crates, in `sb_core::app_host`:

```rust
descriptor(project) -> Result<Arc<Descriptor>>;  edit_descriptor(project, |d| ..) -> Result<()>   // pins and such; the file follows within a second
create(&cx, &template) -> Result<Arc<Descriptor>>      // adds a project to the list, for ed-project; then `project/open`
unsaved(project) -> Vec<UnsavedFile>;  text(shared) -> Text;  log_warning(&Warning)
shared.get::<Projects>()                               // the list, open projects and the selected one
crash::guarded(|| ..) -> Option<R>                     // for threads of your own: a panic outside it and outside commands ends the program
testing::{start_in(&host, folder), auto_save(&host), ScriptedPlatform}
```

- An editor's `load` may run beside that of others, so it must not hold a lock while it waits. When it fails or panics, `unload` is called and
  the other editors go on.
- Log with `tracing`. The field `priority = "high"` also makes it a message box in the page; `details` holds what is only for a bug report.
- `ProjectModel::check` is public now: `project/reload` uses it before it closes the project.

**Used by** core-shell-ui, core-project-ui, all editors. **Tests**: open, edit, close with unsaved files, reload, on a synthetic project through
`headless`; a panicking command leaves the project usable; a task whose project closes.

## core-props

`sb-core/src/props`, `sb-core/src/filter.rs`, `ui/src/lib/props`. §8. No single C# file: the common part of `ParamFieldWindow`, `HavokPropertyView`, `MapMsbPropertyView` and `EditorFilters.cs`.

```rust
props/rows { target, open } -> { rows, columns, version, docs }
props/edit { target, history, edit } -> Changes | null;  props/live { .. }        // null: it has that value already, so no undo step
props/options { source, name } -> Vec<Choice>                                    // Options::Named
pub fn rows_of(object: &dyn Object, &RowOptions { words, open, starts_open, read_only, others, vanilla, columns }) -> Vec<PropertyRow>
pub fn widget_of(ty: &FieldType, attributes) -> Option<Widget>
pub struct Cells { edited, vanilla, columns }    // .make(): the cells of a row that a provider makes by hand, with the marks of the C#
pub struct FieldChange                           // ::of(object, edit, vanilla, words) -> Result<Option<_>>; .swap(object) does and undoes it
pub fn parse(field: &FieldType, text, words) -> Result<Value>;  pub fn format(value) -> String
pub fn step(ty, value, steps, size, range, words) -> Result<Value>;  step_size(ty);  integer_range(ty)
pub mod filter { Filter::parse(text, exact).with_alternates(..); has_status_term(); matches(&Candidate) }
```

`<PropertyGrid target history onnavigate onclose bind:open frozen menu outdated background bind:shares onresized label />` with virtual
rows, all widgets, columns that compare, decorations, context menu (copy value, name and path, revert), multi-edit and `mixed`. `grid.reveal(path)`
scrolls to a row. `defineParts({ name: () => import(..) })` adds the components for `Custom`. `testing.ts` has a provider for component tests.

For who writes a provider:
- `action` gives `None` when nothing would change. The commands call `take_back()` before it, so it sees the value from before a drag.
- `open` has the groups that aren't as they start: opened ones, or closed ones where groups start open (`starts_open`).
- A `Group` with a label and no children is a heading, one without a label a line. Give `columns` a `kind`, because the colours follow it.
- The search text of the fields and similar state lives in the view in Rust; its `view-changed` makes the grid ask again.
- A param's byte arrays (`[0|0]`), FXR numbers (`f123`), and the ranges of bitfields aren't in `parse`; param-edit-core has them.
- A bool field that is neither 0 nor 1 must be sent as a `Number`, or the checkbox hides its value.

**Used by** param-ui-fields and param-ui-shell-lists (`filter`); later every property view. **Tests**: a test provider over a `fields!` struct with
every field type; wrong text shows its message and changes nothing; an edit after the selection moved reaches the first object;
`filter` against `EditorFilters.cs`.

## core-shell-ui

`ui/src/lib/shell`. map-core-2 §13.1, §13.2. C#: `EditorRail.cs`, `Logger/GUI`, `UnsavedChangesPrompt.cs`, popups and menus of `Smithbox.cs`.

The rail, menu bar, project switcher, docking with a layout per editor in `tauri-layout.json`, log lines and window, task progress,
unsaved-changes prompt, and an error panel in place of each panel that fails. Import from `$lib/shell`:

```ts
// src/editors/param/param_ui/panels.ts. The page finds the file; titles are localization keys
definePanels({ 'param/rows': { title, dock?: 'left' | 'center' | 'right' | 'bottom', size?, behind?, open?, closable?, shared?, load } })
defineTools({ 'param/csv': { title, category?, load } })             // pages of the shared panel `param/tools`, which the shell adds
defineOverlays({ 'project/findings': { load } })                      // over whatever editor is shown, once for the shown project; takes no focus and no shortcuts
defineViews('param', { list?, open, close, onactive?, sharedHistory? })              // an editor with several views; without it there is one view 0
defineShortcuts([{ id, context?, whileTyping?, repeat?, run }])      // run(context) -> false: not for me, ask the next one
defineMenus({ editor, file?, edit?, view?, more? })                  // items after those of the shell; more: menus of its own, one for each label
defineDrafts(() => [{ guid, project, name, files, save, discard? }]) // in a component: unsaved things that only the page has

const view = useView()       // in a panel: editor, panel, view, history, active, current, describe(text), close()
openPanel(id, { view?, focus? }), openTool(id), activateEditor(id), navigate('param/select/new/NpcParam/100', project?)
saveCurrent(), saveAll(), undo(), redo(), keyText('Save'), report(error)
closeProject(open), reloadProject(open, before?), removeProject(listed), exitProgram()    // ask about unsaved changes; false when cancelled
```

- `defineShortcuts` and `defineMenus` in a component last as long as it does, and act only for its own view of the shown project. Elsewhere,
  as in `panels.ts`, they act always and return what removes them.
- `context` is a panel, an editor, or a `data-focus="map/viewport"` inside a panel; left out, everywhere. Of several actions for a key the
  one with the most modifiers runs, then the closest one. Save, the tools, undo and redo are the shell's: define them again only for
  a context where they do something else. `whileTyping` as in §10.
- A panel's component takes no props. It is made once per view and stays while another tab, editor or project is shown. A `shared` one, and so
  every tool, follows the active view: read `view.view` where it is used, never once at the start.
- An editor is on the rail when it has panels and `project/editors` says that it is available.
- `discard` runs once the user has agreed to lose the draft and the project is closed. `before` runs between the question and the reload.
- Never call `project/close`, `reload`, `remove` or `app/exit` directly: they refuse while something is unsaved.
- `report(error)` is for a failure that nothing on screen shows. Rejections nobody catches get there by themselves.
- Component tests: `fakeProgram()` in `shell/testing.ts` is core-app-host in the page. `ui/shell.html` shows the shell with made-up editors
  (`?theme=Parchment`, `?labels`, `?empty`).

**Used by** core-project-ui and all editor interfaces. **Tests**: every default edit binding with a focused field; the layout survives a
restart; closing with unsaved files; two projects open at once.

## core-project-ui

`ed-project/src/project_ui`, `ui/src/editors/project/project_ui`. map-core-2 §13.3 but Release, Aliases, Enums and Tools. C#: `ProjectScreen.cs`, `GUI/{ProjectSidebar,ProjectCreateView,ProjectConfigureMenu}.cs`.

The project list with groups and filter, creating in four steps with the C# errors and warnings, import of a `project.json`, the overview with
load, switch, unload, reload, editor toggles and removal, ME3 (make a profile, launch), and deleting backup files. The Param Editor is the only editor that can be switched on; the other toggles
keep their value and say that they aren't ported.

```ts
project/games, search {text, exact}, check ProjectForm -> FormCheck { problems, name, hasProjectFolder, hasDataFolder, newFolder }
project/create NewProject -> guid; import <path> -> guid        // only add it to the list: `project/open` opens it
project/create-folder <name>, storage-folder -> path
project/me3 <guid>, create-profile <guid>, launch <guid>
project/find-backups { guid, kind } -> { id, count, .. }; delete-backups <id>    // exactly those that were found; an old id is a Conflict
```

- An editor's switch works as soon as the editor is registered (`project/games` lists them as `written`). Nothing has to be changed here.
- An editor that fails while a project loads is shown on the project's page with its message and Retry, so the message must tell the user what to do.
- Settings that aren't applied stay with their project while another one is looked at (C# drops them), and are drafts of the shell.
- A missing Oodle library is a warning of the form, not an error: the project still loads.

**Tests**: create, open and remove through `headless` with the scripted `Platform`; the descriptor equals the one C# writes.

## param-assets

`ed-param/src/assets`. map-param-2 §2 to §4. C#: `ParamData.cs` (loaders), `JSON/*`, `META/*`, `Enums/*`, `ParamLocator.cs`.

```rust
pub struct ParamAssets { pub defs, pub type_info, pub meta, pub annotations, pub enums, pub row_name_languages, pub categories, pub layouts, .. }   // a Part
ParamAssets::load(&ProjectModel, &Settings, &Text) -> (ParamAssets, Vec<Warning>)      // reads files: in a task, outside any lock
ParamAssets::load_from(game, assets_folder, Option<&ProjectFiles>, &ParamEditorSettings, &Text)       // for tests
assets.def(param_type) -> Option<&Arc<ParamDef>>; assets.meta(param_type).field("name") -> Option<&FieldMeta>
assets.annotation(type, field, language), assets.param_annotation(type, language)       // language: ParamEditor_Annotation_Language
assets.enums.get(key)?.option("1")?.name(language); categories, layouts and their groups have .name(language) too, empty when there is none
FieldMeta { refs: Vec<ParamRef>, fmg_refs, ext_refs, enum_name, is_bool, .. }     // parsed, for param-references
ParamAssets::read_row_names(game, assets_folder, language_folder, Option<param>, &Text) -> (by param, Vec<Warning>)
read_json::<RowNames>(bytes)                             // also OldRowNames; as System.Text.Json reads: null and repeated keys are fine
```

- `meta.fields` has one entry for each field of the paramdef, in its order, also when there is no META file. A name can be there twice, for different
  versions of the game; `field(name)` gives the first, `sb_params::Column::field_index` the right one.
- A null text in a file is an empty one here.
- META of the project counts only with `Param_Editor_Enable_Param_Meta_Override`, as in C#; `.._Addition` does nothing there. Turning it on copies the app's files
  into the project at the next load. After a change of these settings or of `ParamEditor_Import_Language`, load again.

**Used by** param-bank, param-edit-core, param-ui-fields, param-ui-shell-lists. **Tests**: every file of all 13 games loads; each META as normalised JSON
against the C#; project files over the app's by the rules of §2 there.

## param-bank

`ed-param/src/bank`. map-param-2 §1, §5, §9; map-param §2. C#: `ParamBank.cs`, `StructParam.cs`, `ParamDirtyTracker.cs`, `RowNameHelper.cs` (strip and restore), `ParamVanillaStatus.cs`, parts of `ParamUtils.cs`.

```rust
pub struct ParamBanks { pub primary: Bank, pub vanilla: Bank, pub others: Vec<Bank>, pub start_from_vanilla: bool }      // a Part
bank.get("NpcParam") -> Option<&ParamDoc>; bank.docs(); bank.version() -> u64; version_text(u64) -> Option<String>
bank.stay_params() -> &[StayParam]; bank.map_param(MapParam, "m10_02_00_00"); bank.enemy_model(id)            // DS3; DS2; DS2
ParamDoc { id: DocId, name, .. }; doc.param() -> &Param; doc.rows() -> &[u32]; doc.index(row: u32) -> Option<usize>; doc.row_uid(index) -> u32
doc.rows_with_id(i32); doc.occurrence(index); doc.changes() -> u64
banks.doc(DocId); banks.find(row: u32) -> Option<(&ParamDoc, usize)>; banks.doc_of(row) -> Option<DocId>        // also after a deletion
banks.edit(doc) -> Result<DocEdit>              // set, set_data, set_id, set_name, insert, remove, reorder with uids. Only actions call it
banks.edit_stay(doc, &Column, &Value)           // DS3
banks.status(row) -> VanillaStatus; banks.vanilla_row(row); banks.changed_rows(doc, Against) -> Arc<HashSet<u32>>
banks.field_status(row, field), banks.field_differs(row, field)      // `field` is Column::field_index: names repeat
ParamBanks::refresh_diffs(&TaskContext, docs)   // only fills a cache: the comparisons above are always current
load(&TaskContext), load_other(&TaskContext, name, &ProjectFiles), unload(&mut Project), pending_files(&Project, SaveScope) -> Result<Vec<PendingFile>>
expand_rows(game, version, &mut Param)          // before a paramdef is applied to params of another file
```

The paramdefs come with it: `load` puts `ParamAssets` into the project too. Documents are `DocKey::new("param", "NpcParam")` and
`"MenuParam.stayparam"`. `ParamEditor` loads and saves; an editor can be registered only once, so `reveal` and `navigate`
of param-edit-core are in it too. `start_from_vanilla` is for the upgrader (`_pendingUpgrade`). A missing Oodle library is the error of `load`.

All games, all save rules, bug list §9 as written there. Vanilla rows get ids too, so that columns can compare. The six DS2 generator params of a
map live here (§5.4). The AC6 design binder stays untouched until param-ac-assembly. It registers the `Editor` for `param`.
**Used by** param-edit-core and, later, about 45 files of other areas; keep it small. **Tests**: `ParamBankSaveTests` on synthetic regulations
and binders for every row of the table in §1 there, made and read back by C# through `parity-app`: load, change one value, save, load.
The same over an installed game as an ignored test with `SMITHBOX_GAME_DATA`.

## param-edit-core

`ed-param/src/edit_core`. map-param §2, §4. C#: `Actions/*` but `ParamDeltaImportAction` and `TableGroupNamesChangedAction`, `ParamSelection.cs`, `ParamClipboard.cs`, `ParamCommandQueue.cs`, `ParamRowGroups.cs` (without its delta half), `ParamRow{Operations,Duplicate,Delete}.cs`, `ParamSortTool.cs`,
`ParamFieldUtils.cs`, value parts of `ParamUtils.cs`.

```rust
// Actions, public for other editors. A None has nothing to do and must not become a step
SetFields::new(&Project, Vec<FieldEdit { row, field: ParamField, value }>) -> Result<Option<_>>      // any params, stay params by their uid
InsertRows::new(doc, Vec<DetachedRow>, Place::{At(index), ById(IfTaken::{Next(step), Replace}), InGroup}, NewNames::{Suffix, Keep})
    .selected_in(view).moving(columns)
DeleteRows::new(&Project, doc, rows, Option<view>); ReorderRows::{moved, sorted, to}(..) -> Option<_>; ResetToVanilla::new(&Project, &ParamDoc) -> Result<Option<_>>
duplicate(..), duplicate_to(..), reset_rows(..)                                   // make one of these; .described(..) names the step
HISTORY                                                                           // of every action, whichever view it comes from

pub struct ParamViews;                                                            // a Part, there while the params are loaded
views.get(view)? -> &ParamView; views.open_views(); views.active(); ParamViews::update(&mut Project, view, |view| ..)     // and tells the page
view.param(), view.stay(), view.rows() -> &[u32], view.is_selected(row), view.active_row(), view.select(&[row], SelectMode, clicked), view.back(..)
view.row_search(), view.field_search(), view.compare_row(), view.compare_field()

ParamField::{Id, Name, Column}; ParamField::of(param, "ID" | "Name" | internal name); ParamField::at(param, field_index)
field_value(doc, row, &field) -> Result<Value>; stay.field(name)
parse_field(&field, text, InputRules::of(&settings, meta), &Localization) -> Result<Value>; format_field(&value, rules); step_field(..); integer_range(&field)
```

Commands: `param/views`, `param/view/{state,open,close,activate,select-param,select-rows,search,compare,back}`,
`param/row/{add,duplicate,duplicate-to,duplicate-options,delete,copy,paste,move,sort,rename,set-id,reset}`, `param/clipboard`, `param/reset-preview`,
`param/reset`, and the parser of `param/select/...` strings behind `navigate`. Views and slots as in `ParamViewHandler`.

- The edits take the rows by id, or null for those the view has selected. Send the ids when a text field is committed: the selection can be another by then.
  They answer null when there was nothing to do.
- All views share one history, as in C#. The page says so with `defineViews('param', { .., sharedHistory: true })`; `context.history` and
  `useView().history` are right then.
- `param/row/copy` answers the text for the system's clipboard; the page puts it there. `navigate('param/menu/ctrlVPopup')` is an event only the page acts on.
- The page writes the settings of Duplicate and Paste; the commands read only those of Duplicate. Paste takes its options as arguments.
- `refuse` isn't there: a save has its own copy of the params, so edits and undo needn't wait for it as in C#.
- A copy of a row without a name has none. C# calls it `_1`.
- After a new load the views show the same params, with nothing selected. Row ids are new then.
- `AddGeneratedRowsAction` is `InsertRows` with `ById(Replace)` and `Keep`; its caller sorts the rows, and leaves out those that shall not replace one.

**Used by** param-search-engine, param-ui-shell-lists, param-ui-fields. **Tests**: `assert_undo` for every action with the written param bytes; duplicates and
pasted rows against C#; undoing a delete brings the same id back; a row edited after the selection moved.

## param-search-engine

`ed-param/src/search_engine`. map-param-2 §7. C#: `Mass Edit/Search Engine/*`.

```rust
RowSearch::parse(text, lenient) -> RowSearch; search.run(&Project, view, doc) -> Result<Vec<u32>>    // row ids in order; mistakes come out here
FieldSearch: run(&Project, view, row) -> Result<Vec<ParamField>>; prepare(&cx, doc) for many rows
ParamSearch: run(&Project, view) -> Result<Vec<DocId>>                                                // also params of other projects
VarSearch: run(&cx) -> Result<Vec<String>>; GivenRowSearch: run(&cx, selection, clipboard)            // `selection && id 1`
SearchContext::new(&Project, view); RowSearch::run_on(&cx, doc, rows)                                 // rows of any bank, or copied ones
pub fn help() -> Vec<CommandHelp>
```

`lenient` is for the search bars, strict for mass edit. `propref` works; `fmg` and `modifiedfilter` fail with `Unsupported` until the texts and the finders are there.
The differences from the C# are at the top of `search_engine/mod.rs`, those from the patterns of .NET at the top of `sb-core/src/pattern.rs`.

**Used by** param-ui-shell-lists now; mass edit, finders and MCP later. **Tests**: a table of (param, command) to rows and message, made by the C#
engine: every filter, `!`, `&&`, quotes, regular expressions, wrong input.

## param-ui-shell-lists

`ed-param/src/ui_shell_lists`, `ui/src/editors/param/ui_shell_lists`. map-param §4 (Params, Rows). C#: `ParamEditorView.cs`, `ParamListWindow.cs`, `ParamRowWindow.cs`, `ParamFindMenu.cs`, `ParamPasteMenu.cs`, `ParamToolMenu.cs`, `ParamShortcuts.cs`, `ParamListCategories.cs`,
`ParamPinGroups.cs`, `ParamEditHistoryTool.cs`. `ParamStatisticsMenu` goes with param-references.

Panels `param/params`, `param/rows`, `param/history`; the lists behind them through `list/open`; categories, pins (in the descriptor), search, modified
filter, colours for added and modified, context menus, all shortcuts of the table above that have a feature, several views.

- Lists for `list/open`: `param/params { view, search, closed: ids of headings, pinned }` and `param/rows { view, param, search, pinned }`. The
  panels take `search` and `param` from `param/params/panel` and `param/rows/panel` and pass them on, so a search for fields moves no list.
  A search that fails gives every row; the reason is in the panel's `searchError`.
- Commands: `param/params/{panel, search, pin, export}` and `param/rows/{panel, text, selected, pin, select-all, select-id, step, compare}`. Everything else is
  param-edit-core's. The search for params is kept per view, that for rows is `param/view/search`.
- Entries for the menu of a row or a param go into `menus.ts` (`rowMenu`, `paramMenu`). Shortcuts for the selected rows act in the three
  panels `param/params`, `param/rows` and `param/fields`.
- The third cell of a row in `param/rows` is the field that is compared.
- What acts on the selected rows (`rows: null`) goes through `afterSelecting` of the kit, or it can overtake a selection by key. A dialog keeps the ids of
  `param/rows/selected` from when it was opened.
- Left out so far: the tools for pin groups and for editing categories, table groups, FMG names beside row names, colours of other projects.

**Tests**: against `headless` with a synthetic project: search, select, duplicate, undo, save. A list of 406 rows scrolls there; `tests/ui_shell_lists.rs` reads one of 65,535, the most a file can have.

## param-ui-fields

`ed-param/src/ui_fields`, `ui/src/editors/param/ui_fields`. map-param §2 "Field input", §4 (Fields). C#: `ParamFieldWindow.cs`, `ParamFieldInput.cs`, `ParamFieldSections.cs`, `StayParamFieldWindow.cs`.

The provider for `param/row` and `param/stay`, with labels, help, order, layouts, enums and booleans from param-assets and columns for project, vanilla and the
compared row; the panel `param/fields` with field search, pins, name mode, padding and offsets. It takes the selection from
param-edit-core, so it doesn't wait for the lists.

```rust
ui_fields::{ROW, STAY}   // "param/row", objects are ids of rows; "param/stay", objects are `StayParam::uid`
```

- A path is the field's internal name. Where a paramdef has a name twice, the later ones are `name#<index in the paramdef>`. The ID and the
  name of a row are `ID` and `Name`. `PropertyRow::name` is always the internal name.
- Give the grid a `Target` with `view`: the search, the pins and the compared row of that view are in the rows. Without it all fields are there.
- Rows: name, ID, pinned fields, a line, then the fields in their groups. The groups start open, so `open` has the closed ones: `group:<key of the layout>`.
- What a field refers to, its icon and the like come from a `Decorator` on `ROW` and `STAY`. Graphs and other panels above the fields go into `FieldList.svelte`.
- Commands: `param/fields/panel` (what the panel shows beside the values), `search-stay`, `pin`, `reset` (of one field in all selected rows), `compare`.
  The search for the fields of rows is `param/view/search` of param-edit-core.
- `crates/ed-param/tests/fixtures/param_fields_project` is a small Sekiro project for browser tests; `e2e/param-ui-fields.spec.ts` shows how to open it.

**Tests**: the rows of one param per game against what the C# shows (names, order, text); refused values and their messages; the
commit rules through the real grid.

## What the maintainer is asked to check

The pull request ends with this list. No real game file has been read before it, so the first run is the test.

1. Unpack the `Smithbox-Tauri` download from the pull request's checks and start it. Existing projects and the theme should appear.
2. For each game you have: make a **new** project in an empty folder, open the Param Editor. Do the params load, and is anything listed as a
   warning in the log?
3. Change one value, undo it (the unsaved mark goes), redo it, save. Open the same project in the C# program: is that value the only difference?
4. Add, duplicate, delete and move rows, save, and open it in the C# program again.
5. Start the game with that project for ER, SDT, AC6 or NR: these use the real Oodle library for the first time.
6. Type in a field and leave it by Tab, Enter, a click on another row, and Escape. Only Escape should drop the text.
7. If something fails: the newest file in `Crash Logs` and the log window's Copy.
