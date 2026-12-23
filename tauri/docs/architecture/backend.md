# Architecture: contract, documents, saving, compatibility

Sections 4 to 7 of [architecture.md](../architecture.md).

## 4. Contract

**One registry**, free of Tauri, so tests, the headless host and MCP call the same commands. It is in `sb-contract`. **Tried**:
handlers, scopes, shared values, services, tasks, and the edits of §5.

### 4.1 App, projects and shared values

Settings, keybinds and the project list exist before any project is open, and several projects can be open at once. So there
are two kinds of state and one kind of shared value.

```rust
pub struct Host { pub shared: Shared, /* RwLock<App>, projects by ProjectId, each behind its own RwLock */ }
pub struct App { pub shared: Shared, pub parts: Parts }                        // project list, windows
pub struct Project { pub id: ProjectId, pub shared: Shared, pub parts: Parts } // everything of one open project
pub struct ProjectId(u32);     // new each time a project is opened, so an old one never reaches a reloaded project

project.parts.get::<ParamBanks>()?          // NotLoaded when that editor's data isn't loaded
project.parts.get_mut::<TextBank>()?        // each crate defines its own parts: trait Part: Any + Send + Sync

shared.get::<Settings>() -> Arc<Settings>                 // a snapshot; no lock is held while it is used
shared.update::<Settings>(|s| s.param_editor.x = true)    // copies on write; readers keep what they have
shared.service::<dyn EntityNames>() -> Option<Arc<..>>    // §2, services
```

`Settings`, `Keybinds`, `Localization` and `Theme` are shared values, defined by core-settings. A handler takes one snapshot at
its start and uses it to the end. Locks are taken in the order app, then one project; nothing holds two projects, and a
comparison reads the second project's files into a part of the first.

### 4.2 Commands

Each editor crate has `pub fn register(r: &mut Registry)`, which calls `r.module("ed-param/rows", rows::register)` for each of
its modules.

```rust
pub fn register(r: &mut Registry) {
    r.query("param/rows", rows);             // fn(&Project, A) -> Result<R>          shared lock
    r.edit("param/rename", rename);          // fn(&mut Project, A) -> Result<R>      exclusive lock
    r.task("param/import-csv", import);      // fn(TaskContext, A) -> Result<R>       no lock held
    r.app_query("settings/get", get);        // fn(&App, A) -> Result<R>
    r.app_edit("project/pin", pin);          // fn(&mut App, A) -> Result<R>
    r.app_task("project/open", open);        // fn(TaskContext, A) -> Result<R>, before a project exists
}
#[derive(Deserialize, TS)] #[serde(rename_all = "camelCase")]
pub struct Rename { view: u32, row: u32, name: String }
```

A call is `{ name, project?, args }`. The project is fixed when the call is made, never "the current one". If it was closed
meanwhile the answer is `NotFound`. A project command without a project is `Invalid`.

- **Names** are `<editor>/<verb>`, with the C# endpoint ids (`param`, `map`, `hkx`, ...). A package with many adds a part:
  `map/nav/generate`.
- **Transports** of `lib/api`: Tauri, HTTP (headless host), mock (tests), and the WebSocket for frames (§9). Tauri has two
  commands, `call` and `bytes`, which returns `tauri::ipc::Response` for textures, audio and large arrays. Both answer from
  `spawn_blocking`. A small call took 2-6 ms (conditions in §9): ask for a window, never per cell.
- **Order.** Calls run concurrently, so two quick edits could arrive swapped. `call` therefore sends edits one after another,
  and a query waits for the edits issued before it. Nobody has to think about it, provided all calls go through `call`.
- **Locks.** `parking_lot::RwLock`, taken by the dispatcher and `TaskContext` only; handlers get the reference and can't
  lock twice. No file access, process access or compression inside an `edit`. The renderer never takes the exclusive lock.
- **Panics** are caught per command and return `Internal`. An edit that panicked marks its editor's files unsaved.

### 4.3 TypeScript

`A: DeserializeOwned + TS`, `R: Serialize + TS`. The registry collects the declarations (visit both dependencies and generics
in ts-rs, or element types go missing) and writes **one file per module**, `ui/src/bindings/<crate>/<module>.ts`. It holds the
types of that module and adds its commands to the common interface, so two packages never write the same file:

```ts
export interface Rename { view: number; row: number; name: string }
declare module '$lib/api' {
  interface ProjectCommands { 'param/rename': { args: Rename; result: Changes } }      // or AppCommands
}
```

Types of `sb-contract` are in `bindings/contract.ts` and imported. A type another module defines is repeated, which is harmless
because TypeScript compares structure. The files are committed. A test per module fails when its file is out of date
(`UPDATE_BINDINGS=1 cargo test -p <crate>` writes them).

```ts
const api = useProject()                       // from the panel's context; keeps its project when the user switches
await api.call('param/rename', { view, row, name })      // wrong names or types don't compile
await callApp('settings/get', { keys })
```

### 4.4 What an editor registers

Commands, and one object for everything the shell and the host need from it. All methods but `id` and `available` have a
default.

```rust
pub trait Editor: Send + Sync {
    fn id(&self) -> &'static str;                                              // "param", as in C#
    fn available(&self, descriptor: &Descriptor) -> Availability;  // EditorConditions.cs
    fn load(&self, cx: &TaskContext) -> Result<()>;                            // puts its parts into the project
    fn unload(&self, project: &mut Project);
    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile>;
    fn save(&self, cx: &TaskContext, what: SaveScope) -> Result<SaveReport>;   // the current file, or everything
    fn reveal(&self, project: &mut Project, view: u32, objects: &[u32]);       // §5, selection after undo
    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()>; // `param/select/...`
    fn refuse(&self, project: &Project, history: HistoryId) -> Option<String>; // why edits are refused right now
}
r.editor(Arc::new(ParamEditor));
r.provider("param/row", Arc::new(RowProvider));        // §8
r.decorator("param/row", Arc::new(References));        // §8
r.service::<dyn OpenMaps>(Arc::new(MapSessions));      // §2
```

### 4.5 Errors, events, lists

**Errors.** One type. The page shows `message`; code branches on `code`, never on text.

```rust
pub struct AppError { pub code: ErrorCode, pub message: String, pub details: Option<String> }
pub enum ErrorCode { Invalid, NotFound, NotLoaded, Refused, Conflict, Unsupported, Cancelled, Io, Internal }
```

`message` is already localized. `Refused` is an action's stated reason ("the map is being saved"). Format errors keep the
file path and offset in `details`.

**Events.** Few and small; they say *what* changed, the page asks for the rest. Those of a project carry its id. A command's
events are sent after its lock is released, in the order they were made.

| Event | Content |
|---|---|
| `doc-changed` | project, history or cause, version, documents, ids changed (or "all") |
| `view-changed` | project, editor, view: selection, filter or active object |
| `files-changed` | project, which files are unsaved |
| `task` | project if any, id, title, progress, message, state |
| `navigate` | project, a command as in the C# queue (`param/select/new/NpcParam/100`) |
| `projects-changed` | open projects, the selected one, load state |
| `log`, `settings-changed`, `locale-changed` | |

Every answer about a document carries its version; `resource` drops an answer older than the newest event it has seen.

**Lists.** `list/open` runs filter and sort in Rust and returns `{ list, version, count }`; `list/window { list, first, count }`
returns formatted cells for what is on screen (overscan of one page). Fixed row height, or heights known in Rust. After a
change the same list keeps its id and gets a new version. Jump, type-ahead, Ctrl+A and Shift ranges are commands on the
list, because the page doesn't have the rows. Everything above about 200 entries uses this.

### 4.6 Ids

**One counter per project.** Param rows, map entities, Havok objects, FLVER parts, documents (`DocId`): whatever an action,
list, selection or property grid points at has a `u32` from `project.ids(count)`. It is never given out again, also not after
the document is reloaded. So an id alone says which object it is, one list can hold objects of several files, and an outdated
id gives `NotFound` instead of the wrong object.

- A document takes a block of ids when it loads, and further blocks as objects are added. `sb_edit::IdMap` turns an id into
  the document's own index (a Havok `ObjectId`, a slot of rows) and back. Each part has a map from id block to document.
- An inline Havok record isn't an object with an id. It is reached by its owner's id and a path.
- An edit names the object by id, never "the selected one": the selection may have moved by the time a text field is left.
- Ids are never written to a file. 64-bit values and hashes cross as text.

### 4.7 Tasks

For anything that can take more than 100 ms. Starting one returns a `TaskId` at once. The project is fixed when it starts.

```rust
fn import(cx: TaskContext, args: ImportCsv) -> Result<ImportReport> {
    let (layout, version) = cx.read(|project| columns(project, &args))?;   // short shared lock
    let edits = parse(&args.path, &layout, |done, all| cx.progress(done, all))?;   // Err(Cancelled) once cancelled
    cx.edit(|project| {                                                    // short exclusive lock, one step
        project.check_version(args.doc, version)?;                         // Conflict if it was edited meanwhile
        project.execute(HISTORY, Box::new(SetFields::new(edits)))
    })?;
    Ok(report)
}
```

A task whose project closes gets `Cancelled` at its next step. Results are kept until fetched with `task/result`. At most as
many heavy tasks as cores; loading for the viewport goes first.

## 5. Documents, edits, undo

The types are in `sb-contract`; `sb-edit` adds the methods to `Project` through its trait `Edit`. **Tried**, in a smaller form.

```rust
pub struct HistoryId { pub editor: &'static str, pub view: u32 }
pub trait Action: Send + Sync {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes>;
    fn undo(&mut self, project: &mut Project) -> Result<Changes>;
    fn describe(&self) -> Description;            // name and details for the history list
}
pub struct Changes { pub docs: Vec<DocId>, pub ids: ChangedIds, pub reveal: Option<Reveal> }   // ChangedIds: All, or a list
pub struct Reveal { pub editor: &'static str, pub view: u32, pub objects: Vec<u32> }           // select these afterwards
```

### 5.1 Four ways to change a document

| Method | For | History | Unsaved mark, redo |
|---|---|---|---|
| `execute(history, action)` | every edit | one step | set; redo is cleared |
| `live(history, action)` | a value shown while it is dragged, typed or picked | none | untouched |
| `trial(\|project\| ...)` | Mass Edit Preview: run it, look, roll back | none | untouched; no events |
| `replace(doc, change)` | param upgrade, row name import, reload | drops the steps that touched the document | set as the change says |

- **Live.** One at a time per project. The next `live`, any `execute`, `undo` or save takes it back first, so a save never
  holds a value that wasn't applied. Letting go sends the normal edit; Escape sends `live/cancel`. It sends `doc-changed`, so
  viewports follow. This is `FxLiveEdit.cs`, with its rule about saves met by taking the value back.
- **Gizmo drags** don't touch the document. The viewport holds temporary transforms and draws with them (`SetTemporaryTransform`
  in C#). On release it sends one edit through the dispatcher, like the page does.
- **Trial** runs under the exclusive lock and undoes what it executed, also after an error. The caller puts back what isn't
  part of a document (Mass Edit: clipboard and variables).
- **Replace** is for what C# can't undo either. The param upgrade: prepare on a snapshot, check the version, write
  `regulation.bin.prev` and stop if that fails, `replace`, save at once from the new vanilla regulation.

### 5.2 Histories

- Histories belong to an editor view, as `ActionManager` does in C#; `HistoryId` follows what the C# editor does (per view or
  per file). Actions act on the whole project, so one step can change params and text (weapon generator).
- `execute`, `undo` and `redo` do everything around the action in one place: ask `Editor::refuse`, dirty state, version, moving
  the step, `doc-changed`, then `reveal` and `view-changed`. The order is that of `UndoStack.cs`.
- Compound steps undo in reverse. A viewport compound undoes its children in **forward** order.
- **An action that fails leaves the data as it was.** Check everything first, then change. An action stores old values, not
  copies of files, unless the C# does.
- **Stable ids** (§4.6). Undoing a delete gives the same id back, and redo inserts the very objects made the first time.
- Undo and duplicate also move the selection in C#. They say so in `reveal`, and `assert_undo` checks it.

Every step keeps the documents it touched (`Changes.docs`, plus any the action adds). On that rest:

| Method | C# | Used for |
|---|---|---|
| `drop_touching(doc)`, `count_touching(doc)` | `RemoveActionsTouching`, `CountActionsTouching` | unloading or replacing a document **must** call the first; the unload prompt shows the second |
| `keep_only(history, docs)` | `KeepOnlyActionsTouching` | Time Act, when another file is opened |
| `take(history)`, `restore(history, steps)` | `TakeHistory`, `RestoreHistory` | models set aside and opened again |
| `push_done(history, action)` | `ExecuteAppliedAction`, `PushDone` | brush strokes that are already painted |
| `group(history, description, \|project\| ...)` | `PushSubManager` | Mass Edit: many actions, one step; rolls back if one fails |
| `undo_to(step)`, `redo_to(step)`, `steps(history)` | the same | the history list |
| `docs_in_history()` | | keeps files loaded that a step still needs (Havok) |

A step over maps A and B goes as a whole when A is unloaded. B's data stays as it is and so does its unsaved
mark, but undoing an older step of B now leads to a state its file never had, so B counts as changed until it is saved. Test
this with two maps.

### 5.3 Unsaved files

Per file. This is `UndoEditState` plus the step it belongs to, because several histories can touch one file: undoing a step
that isn't the file's latest is a state the file never had. **Tried**, including an edit during a save.

```rust
impl DocState {
    fn done(&mut self, step: StepId) { self.undo.push((step, self.current)); self.fresh(); }     // redo too, as in C#
    fn undone(&mut self, step: StepId) { match self.undo.pop() {
        Some((top, before)) if top == step => self.current = before,
        _ => { self.undo.clear(); self.fresh() } } }
    fn dropped(&mut self) { self.undo.clear() }                      // a step of this file was dropped with another file
    fn begin_save(&self) -> u64 { self.current }                    // when serialising
    fn end_save(&mut self, state: u64) { self.saved = state }       // once written: later edits stay unsaved
}
```

A document that is only unloaded drops its state with it. Files with their own rule keep it (`EditState`: any edit is unsaved
until saved; params: `ParamDirtyTracker`).

### 5.4 One owner per document

Data that two editors show exists once. The case that matters is **DS2's map generators**: the Map Editor's enemies, objects and
locations are rows of six params per map (`generatorregistparam_<map>` and five more), which the Param Editor shows too and
saves to the same `Param/<name>.param` files. In Rust these params belong to `ParamBanks`.

- A DS2 map entity stores the param and the ids of its rows. It has no copy of the values.
- Its actions change, add and delete rows through `ParamBanks` and report both the params and the map in `Changes.docs`.
- Both saves write that one copy and clear the same unsaved mark.
- Test: edit a generator in the map and another row of that param in the Param Editor, save params, find both in the file.

## 6. Saving and crash recovery

Follow map-core §9 step by step. In the new structure:

1. Take back a live value. Under the shared lock: serialise, `begin_save`, reserve the target files. Then release it.
2. On a worker: compress and encrypt, run the game-read guard on the final bytes (a fatal finding holds the save), write
   `.temp`, copy the old file to `.prev`, rename over. `.backup/<time>/` and `.bak` by the same settings. Pairs roll back.
3. `end_save` and release the files. Saves of one editor run one at a time.

Binders are read again at save time and only the edited entries replaced, so two editors can save into one file. Everything
goes through `sb-project`'s `Vfs::write`; no package calls `std::fs::write` on a project file. The DES `.dcx` mirror lives there.

**Closing, unloading, reloading** ask `files/unsaved`, wait for running saves, offer Save all, Discard, Cancel, then check again.
The window closes only when Rust says so, not the page.

**Crashes.** A panic in a command is one error. The panic hook writes the log; a panic outside a command also saves unsaved
files to `<project>/.recovery/<time>/`, best effort (the C# folder and naming). 

**A dead page.** The documents are in Rust, so a page that reloads asks for its views again and nothing is lost. But on Windows and
Linux Tauri doesn't say when the page's process ends, and the reload key is suppressed. So `app` watches it: the page sends
`page/alive` every 2 s, and after 15 s without one Rust reloads the webview, then recreates the window, then shows a native
dialog that offers to save everything. A hidden or minimised window may send late and isn't judged. On Windows `app` also subscribes
to `ICoreWebView2::add_ProcessFailed` through `with_webview`, which reports the end at once.

## 7. Compatibility with the C# program

Users switch back and forth, so both read what either writes.

- Same app data folder (`%LocalAppData%\Smithbox\v3`, elsewhere .NET's `LocalApplicationData`), same files and names:
  `Configuration/` (settings, theme, bindings), `Projects/`, and in a project `.smithbox/`.
- `sb-settings::json` writes as `System.Text.Json` does: indentation, escaping (both encoder modes), number format, key order.
  Enums keep the C# numbers. Settings keep their C# keys (`TextEditor_...`).
- **Unknown keys are kept** and written back, so a newer version of either program loses nothing. A file that can't be read
  is copied to `.bak` before defaults are used; if that fails it isn't written in this session, as in C#.
- New settings go in new files (`tauri-layout.json`, `tauri-settings.json`), which the C# ignores.
- Settings files are read again before writing and only changed keys are replaced, in case the other program is open.
- Paths compare with `sb_io::encoding::to_lower_invariant`; file lists sort by the .NET culture order (`icu_collator`, root).
- Assets come from `src/Smithbox.Data/Assets` in development and are Tauri resources in a release (556 MB). One function,
  `Assets::path`, finds them. The page gets only fonts and icons directly.

