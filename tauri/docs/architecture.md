# Shared architecture of the Tauri 3 rewrite

Every package is written against this. `decisions.md` holds what was settled before it, the `map-*.md` files say what each
package covers. The C# program is the reference for behaviour; where this document and a map disagree about *structure*,
this one wins. Sketches marked **tried** were compiled and run outside the repository; the others are designs.

Contents: 1 decisions, 2 crates, 3 UI, 4 contract, 5 documents and undo, 6 saving, 7 compatibility, 8 properties,
9 viewport, 10 input, text and themes, 11 tests, 12 working in parallel, 13 waves, 14 merged and dropped, 15 risks.

## 1. Decisions in short

| Topic | Choice |
|---|---|
| Host | Tauri 3 (3.0.0-alpha.7, pinned exactly), used by `tauri/app` only |
| UI | Svelte 5 (runes), Vite 8, TypeScript 6.0.3, pnpm, in `tauri/ui` |
| State | Rust owns documents, selection and history. The page holds views of them |
| Contract | One registry of typed commands; TypeScript generated from Rust with ts-rs; four transports |
| Undo | One history per editor view, as in C#; steps are Rust actions on the project |
| Values | Cross as text, formatted and parsed in Rust only |
| Properties | One `PropertyProvider` over `sb-fields`, one `<PropertyGrid>` |
| Viewport | wgpu offscreen in Rust, frames pulled over a loopback WebSocket into a canvas |
| Files | The same app data, project and JSON files as the C#, readable by both |

## 2. Crates

A crate may use only crates in rows above its own (within a row, only to the left). Only `app` depends on Tauri. The table
was checked by script against the dependencies of every package: no cycles.

| Layer | Crates and the packages in them |
|---|---|
| Formats | `sb-io sb-fields sb-containers sb-params sb-scripts sb-assets sb-havok sb-msb sb-nav sb-mapfiles sb-fx sb-gfx sb-facegen` (exist or being ported). Know nothing of projects. script-esd-dlse-edd goes in `sb-fx` |
| Engines, no app types | `sb-fbx` visual-fbx · `sb-fxmodel` visual-fx-model, -runtime · `sb-recast` · `sb-hkgeom` havok-geometry-* · `sb-navmesh` maptools-nav-* but the UI · `sb-collision` maptools-collision-geometry · `sb-anim` havok-anim-codec · `sb-lua` the five Lua language packages · `sb-sound` script-sound-formats · `sb-texture` visual-texture-codec |
| Shared logic | `sb-settings` core-settings · `sb-project` core-vfs, core-project-model, renderer-locators · `sb-edit` core-save-undo · `sb-core` core-app-host, core-props, core-reference-helpers · `sb-gameread` core-game-read-* · `sb-process` core-game-link, core-event-flags |
| Renderer | `sb-viewport` renderer-math-camera, -undo-selection (no GPU) · `sb-resources` renderer-material-definitions, -animation-data · `sb-clip` havok-anim-clip · `sb-render` every other renderer-* but -icons and -rendering-tool |
| Editors | `ed-text ed-param ed-project ed-files ed-preview ed-texture ed-material ed-fx ed-facegen ed-projectile ed-sound ed-gparam ed-emevd ed-esd ed-tae ed-animation ed-havok ed-map ed-maptools ed-model ed-cutscene ed-lua ed-tools`, in that order |
| Top | `sb-servers` MCP and Soapstone · `app` the Tauri host · `headless` the same registry over HTTP and WebSocket, for development and browser tests |

A package goes in the crate of its editor. The ones that don't follow from their name:

- `ed-param` also holds param-assets (the data loaders). `ed-project`: core-project-ui, core-metadata-ui,
  core-preferences-ui. `ed-files`: core-file-browser. `ed-preview`: core-composition, core-preview-tools.
- `ed-texture`: renderer-icons, visual-scaleform-reloader. `ed-havok`: Havok and Behavior editors, BHV included.
- `ed-map`: param-map-links, script-gparam-viewport, renderer-rendering-tool, havok-break-data (all need the map session).
- `ed-model`: visual-character-scale. `ed-tools`: param-row-name-generator, param-merge-full-mod, havok-dev-tools.
- UI only: core-ui-kit, core-shell-ui, core-code-editor. core-updater-release: `app` and `tauri/packaging` (`release/` folders are git-ignored).

**Against the order.** When a lower crate needs something from a higher one, it declares a trait in `sb-core/src/services/`
and the higher crate registers an implementation at start-up: entity names, "used by" lookups for references, thumbnails,
`FullModMerger` (bytes in, bytes out per format). A missing service is normal: the feature hides itself.

**Third-party crates** (all entered once, by `arch-scaffold`): tokio, parking_lot, serde, serde_json, ts-rs 12, tracing,
thiserror, fancy-regex, icu_collator, notify, wgpu 31, bytemuck, glam, image, cpal, arboard, rmcp, tonic, windows (Windows
only), tungstenite. Ruled out: tauri-specta (its release candidate needs Tauri below 3.0.0-beta and is itself unfinished).

## 3. UI

**Why Svelte.** Grids with thousands of cells, drags and timelines need updates that touch one node; Svelte 5 does that
without memo rules that many parallel authors would each get wrong. The heavy parts (dockview, CodeMirror, virtual-core)
are framework-neutral, so little depends on the choice. React is the alternative with the larger ecosystem; Solid 2 is a new
major version. Versions on npm, checked: svelte 5.63.0, vite 8.4.5, @sveltejs/vite-plugin-svelte 7.4.0, vitest and
@vitest/browser-playwright 5.1.2, vitest-browser-svelte 3.1.0, @playwright/test 1.66.1, svelte-check 4.8.2, prettier 3.10.3
with prettier-plugin-svelte 4.2.0, @tauri-apps/api 3.0.0-alpha.4 (tag `next`), dockview-core 8.11.1,
@tanstack/virtual-core 3.22.2, codemirror 6.0.2, @xyflow/svelte 2.1.0, elkjs 0.12.2, uplot 1.6.32.
**Pin TypeScript 6.0.3**: svelte-check fails with 7.1.2. No ESLint: svelte-check and prettier are the gate.
Icons use the C# program's own `Fonts/forkawesome-webfont.ttf` (the npm package is deprecated).

```
tauri/ui/src/
  bindings/<crate>.ts        generated, committed, never edited
  lib/api/                   call, bytes, events, resource, transports        core-app-host
  lib/kit/                   inputs, dialogs, menus, virtual list, trees      core-ui-kit
  lib/shell/                 rail, docking, menus, commands, log              core-shell-ui
  lib/props/                 PropertyGrid                                     core-props
  lib/code/                  code editor                                      core-code-editor
  lib/viewport/              canvas, input, camera panel                      renderer-viewport-ui
  editors/<editor>/<package>/panels.ts, *.svelte, *.test.ts
tauri/ui/e2e/<package>.spec.ts
```

The shell finds panels with `import.meta.glob('/src/editors/*/*/panels.ts')` and their components load lazily, so adding a
panel edits no shared file and each editor is its own chunk.

```ts
export default definePanels({
  'param/rows': { title: 'PARAM_ROWS', dock: 'left', load: () => import('./RowList.svelte') },
})
```

**State in the page.** Two kinds only: `resource(...)`, a cached query result fetched again when an event says its document
changed, and `$state` for what nobody else cares about (scroll, open nodes, column widths). Never a second copy of document
data. If a tool, the viewport or MCP could need it (selection, filters, the active view), it lives in Rust.
Docking is dockview-core, several views per editor. The layout is saved in a file of its own, not `imgui.ini`.

## 4. Contract

**One registry**, free of Tauri, so tests, the headless host and MCP call the same commands. Each editor crate has
`pub fn register(r: &mut Registry)`, which calls the `register` of each of its modules. **Tried**, but for tasks.

```rust
pub fn register(r: &mut Registry) {
    r.query("param/rows", rows);        // fn(&Project, A) -> Result<R>       shared lock
    r.edit("param/rename", rename);     // fn(&mut Project, A) -> Result<R>   exclusive lock
    r.task("param/upgrade", upgrade);   // fn(TaskContext, A) -> Result<R>    no lock held
}
#[derive(Deserialize, TS)] #[serde(rename_all = "camelCase")] #[ts(export)]
pub struct Rename { view: u32, uid: u32, name: String }
```

`A: DeserializeOwned + TS`, `R: Serialize + TS`. The registry collects the declarations (visit both dependencies and generics
in ts-rs, or element types go missing) and writes `bindings/<crate>.ts`. A test fails when the file is out of date.

```ts
export interface Commands { 'param/rename': { args: Rename; result: Changes }; /* ... */ }
const rows = await call('param/rows', { view, first, count })          // wrong names or types don't compile
```

- **Names** are `<editor>/<verb>`, with the C# endpoint ids (`param`, `map`, `hkx`, ...). A package with many adds a part:
  `map/nav/generate`.
- **Transports** of `lib/api`: Tauri, HTTP (headless host), mock (tests), and the WebSocket for frames (§9). Tauri has two
  commands, `call(name, args)` and `bytes(name, args)`, which returns `tauri::ipc::Response` for textures, audio and large
  arrays. Both answer from `spawn_blocking`. A small call took 2-6 ms (conditions in §9): ask for a window, never per cell.
- **Order.** Calls run concurrently, so two quick edits could arrive swapped. `call` therefore sends edits one after another,
  and a query waits for the edits issued before it. Nobody has to think about it, provided all calls go through `call`.
- **Locks.** `parking_lot::RwLock` around each project, taken by the dispatcher only; handlers get the reference and can't
  lock twice. No file access, process access or compression inside an `edit`. The renderer never takes the exclusive lock.
- **Panics** are caught per command and return `Internal`. An edit that panicked marks its editor's files unsaved.

**Errors.** One type. The page shows `message`; code branches on `code`, never on text.

```rust
pub struct AppError { pub code: ErrorCode, pub message: String, pub details: Option<String> }
pub enum ErrorCode { Invalid, NotFound, NotLoaded, Refused, Conflict, Unsupported, Cancelled, Io, Internal }
```

`message` is already localized. `Refused` is an action's stated reason ("the map is being saved"). Format errors keep the
file path and offset in `details`.

**Events.** Few and small; they say *what* changed, the page asks for the rest.

| Event | Content |
|---|---|
| `doc-changed` | history or cause, version, documents, ids changed (or "all") |
| `view-changed` | editor, view: selection, filter or active object |
| `files-changed` | which files are unsaved |
| `task` | id, title, progress, message, state |
| `navigate` | a command as in the C# queue (`param/select/new/NpcParam/100`) |
| `log`, `settings-changed`, `project-changed`, `locale-changed` | |

Every answer about a document carries its version; `resource` drops an answer older than the newest event it has seen.

**Lists.** `list/open` runs filter and sort in Rust and returns `{ list, version, count }`; `list/window { list, first, count }`
returns formatted cells for what is on screen (overscan of one page). Fixed row height, or heights known in Rust. After a
change the same list keeps its id and gets a new version. Jump, type-ahead, Ctrl+A and Shift ranges are commands on the
list, because the page doesn't have the rows. Everything above about 200 entries uses this.

**Ids** are `u32`, or integers below 2^53. An edit names the object by id, never "the selected one": the selection may have
moved by the time a text field is left. 64-bit values and hashes are text.

**Tasks.** For anything that can take more than 100 ms. Starting one returns a `TaskId` at once.

```rust
fn upgrade(cx: TaskContext, args: Upgrade) -> Result<UpgradeReport> {
    let input = cx.read(|project| snapshot(project, &args))?;       // short shared lock
    for (i, param) in input.params.iter().enumerate() {
        cx.progress(i, input.params.len(), &param.name)?;           // Err(Cancelled) once cancelled
    }
    cx.edit(|project| project.execute(HISTORY, Box::new(action)))?; // short exclusive lock, one step
    Ok(report)
}
```

If the document's version moved between `read` and `edit`, the task re-checks its input or returns `Conflict`. Results are
kept until fetched with `task/result`. At most as many heavy tasks as cores; loading for the viewport goes first.

## 5. Documents, edits, undo

**Tried**, in a smaller form.

```rust
project.part::<ParamBanks>()?          // NotLoaded when that editor's data isn't loaded
project.part_mut::<TextBank>()?        // each crate defines its own parts: trait ProjectPart: Any + Send + Sync

pub struct HistoryId { pub editor: &'static str, pub view: u32 }
pub trait Action: Send + Sync {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes>;
    fn undo(&mut self, project: &mut Project) -> Result<Changes>;
}
project.execute(id, Box::new(action))?;            // the only way to change a document
project.preview(id, gesture, Box::new(action))?;   // a drag: replaces the gesture's previous step
project.cancel(id, gesture)?;                      // Escape during a drag
```

- Histories belong to an editor view, as `ActionManager` does in C#; `HistoryId` follows what the C# editor does (per view or
  per file). Actions act on the whole project, so one step can change params and text (weapon generator).
- `execute`, `undo` and `redo` do everything around the action in one place: dirty state, version, event, moving the step.
  Order and limits are those of `UndoStack.cs`, with its refusal reasons, undo-to-here and compound steps. A viewport
  compound undoes its children in **forward** order; the general one in reverse.
- **An action that fails leaves the data as it was.** Check everything first, then change. An action stores old values, not
  copies of files, unless the C# does.
- **Stable ids.** Param rows, map entities and Havok objects have ids that survive edits; undoing a delete gives the same id
  back. Actions, selection, lists and the viewport use ids, never indices or references.
- `Changes { docs, ids }` lists what changed, so the renderer and lists update only that.

**Dirty state** is per file. This is `UndoEditState` plus the step it belongs to, because several histories can touch one
file: undoing a step that isn't the file's latest is a state the file never had. **Tried**, including an edit during a save.

```rust
impl DocState {
    fn done(&mut self, step: StepId) { self.undo.push((step, self.current)); self.fresh(); }     // redo too, as in C#
    fn undone(&mut self, step: StepId) { match self.undo.pop() {
        Some((top, before)) if top == step => self.current = before,
        _ => { self.undo.clear(); self.fresh() } } }
    fn begin_save(&self) -> u64 { self.current }                    // when serialising
    fn end_save(&mut self, state: u64) { self.saved = state }       // once written: later edits stay unsaved
}
```

Files with their own rule keep it (`EditState`: any edit is unsaved until saved; params: `ParamDirtyTracker`).

## 6. Saving and crash recovery

Follow map-core §9 step by step. In the new structure:

1. Under the shared lock: serialise, `begin_save`, reserve the target files. Then release it.
2. On a worker: compress and encrypt, run the game-read guard on the final bytes (a fatal finding holds the save), write
   `.temp`, copy the old file to `.prev`, rename over. `.backup/<time>/` and `.bak` by the same settings. Pairs roll back.
3. `end_save` and release the files. Saves of one editor run one at a time.

Binders are read again at save time and only the edited entries replaced, so two editors can save into one file. Everything
goes through `sb-project`'s `Vfs::write`; no package calls `std::fs::write` on a project file. The DES `.dcx` mirror lives there.

**Closing, unloading, reloading** ask `files/unsaved`, wait for running saves, offer Save all, Discard, Cancel, then check again.
The window closes only when Rust says so, not the page.

**Crashes.** A panic in a command is one error. The panic hook writes the log; a panic outside a command also saves unsaved
files to `<project>/.recovery/<time>/`, best effort (the C# folder and naming). If the page dies or reloads, nothing is lost:
the documents are in Rust and the page asks for its views again.

## 7. Compatibility with the C# program

Users switch back and forth, so both read what either writes.

- Same app data folder (`%LocalAppData%\Smithbox\v3`, elsewhere .NET's `LocalApplicationData`), same files and names:
  `Configuration.json`, `Keybinds.json`, `Mousebinds.json`, themes, `Projects/`, and in a project `.smithbox/`.
- `sb-settings::json` writes as `System.Text.Json` does: indentation, escaping (both encoder modes), number format, key order.
  Enums keep the C# numbers. Settings keep their C# keys (`TextEditor_...`).
- **Unknown keys are kept** and written back, so a newer version of either program loses nothing. A file that can't be read
  is copied to `.bak` before defaults are used; if that fails it isn't written in this session, as in C#.
- New settings go in new files (`tauri-layout.json`, `tauri-settings.json`), which the C# ignores.
- Settings files are read again before writing and only changed keys are replaced, in case the other program is open.
- Paths compare with `sb_io::encoding::to_lower_invariant`; file lists sort by the .NET culture order (`icu_collator`, root).
- Assets come from `src/Smithbox.Data/Assets` in development and are Tauri resources in a release (556 MB). One function,
  `Assets::path`, finds them. The page gets only fonts and icons directly.

## 8. Properties

One contract for params, map entities, Havok objects, FLVER, materials, FX, events, lights. Text fields, reference jumps,
colour pickers, "modified" marks, copy path and multi-edit are written once, in `core-props`. The types compile and
text was parsed and set through `sb-fields`; no provider has been written yet.

```rust
pub trait PropertyProvider: Send + Sync {
    fn rows(&self, project: &Project, target: &Target, open: &[String]) -> Result<Vec<PropertyRow>>;
    /// The one action for this edit on every object of the target. Checks it; changes nothing
    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Box<dyn Action>>;
}
pub struct Target { pub source: String, pub objects: Vec<u32> }     // "map/entity", "param/row", "hkx/object"
pub struct PropertyRow {
    pub path: String,             // sb-fields path: "EntityData.EntityID", "EntityGroupIDs[3]"
    pub name: String,             // the C# name, for search, mass edit and copying
    pub label: String, pub help: String, pub depth: u8,
    pub widget: Widget,           // Text Number Bool Enum Flags Vector Color Bytes Group List Custom
    pub cells: Vec<Cell>,         // one per column: project, vanilla, comparison
    pub read_only: bool, pub children: u32,
    pub decorations: Vec<Decoration>,   // hint, reference with link, warning, menu
}
pub struct Cell { pub text: Vec<String>, pub mixed: bool, pub differs: bool }     // vectors have several parts
pub enum PropertyEdit { Set { path, text: Vec<String> }, Insert { path, index }, Remove { path, index }, Revert { path } }
```

- Editors register a provider per `source`; `props/rows`, `props/edit`, `props/preview` and `props/cancel` are the only
  commands, and `<PropertyGrid {target} {history} />` the only view. An editor adds decorations through a
  `Decorator` trait and special rows with `Custom`, whose component it registers by name.
- `rows` returns closed groups with a child count; the grid sends the paths that are open. Metadata (labels, help, order,
  hidden, enums) is applied in the provider, using the C# names and files.
- Text is parsed with `FieldType::parse`, which gives the message shown under the field. Numbers accept what the C# accepts.
  The page never does arithmetic on values: a drag sends steps, Rust adds them.
- Plain structs get access from `sb_fields::fields!`. Param rows and Havok objects implement `sb_fields::Object` with a
  descriptor built at run time. Search, diff and mass edit use `walk` and `diff` on the same trait.
- `sb-fields` keeps its own `Value`; `sb-params::Value` converts at the edge.

## 9. Viewport

The renderer map's option (c) is accepted: **wgpu renders offscreen in Rust, the page shows frames in a canvas**. It works on
every platform with any number of docked viewports under ordinary menus, and runs in tests without a screen. Rendering in the
page is out: WebKitGTK has no WebGPU (checked: `navigator.gpu` is missing), and WebGL 2 has no compute shaders or storage
buffers. A native surface behind a transparent page is the fallback, for a platform that fails the gate.

**Frames travel over a WebSocket on 127.0.0.1, not Tauri's IPC.** Median time for one frame to reach the page, real Tauri
3.0.0-alpha.7 window, two runs:

| | `invoke` | custom protocol | loopback HTTP | loopback WebSocket |
|---|---|---|---|---|
| 1080p YUV 4:2:0 (3.1 MB) | 27-43 ms | 32 ms | 18-19 ms | **10 ms** |
| 1080p RGBA (8.3 MB) | 82-83 ms | 64-65 ms | 50-90 ms | **29-61 ms** |
| 1440p RGBA (14.7 MB) | 114-177 ms | 165-170 ms | 133-134 ms | **53-67 ms** |

Conditions: WebKitGTK 2.52 under Xvfb without a GPU, a debug build, a busy 4-core machine, dummy frames (no rendering,
readback, conversion or drawing). Only the ranking is meant to carry over. **WebView2, which most users have, is not
measured**; its shared buffers are the next thing to try there if the socket is slow.

- The socket listens on a random port and accepts only the app's `Origin` and a token made at start-up, sent first.
- The page asks, Rust answers when the image differs; one request in flight per viewport. While moving: YUV and lower
  resolution. At rest: one full RGBA frame.
- Each frame has a header (viewport, number, size, format, camera matrices, flags) for labels and the compass drawn in the DOM.
- `trait FramePresenter` hides the transport from `sb-render`.
- Camera, picking, gizmos and selection are in Rust. The page sends raw input, joined per animation frame.
- The render thread owns the scene. It learns of changes from `Changes`, reads documents under a short shared lock, and keeps
  its own copies. Shaders are rewritten in WGSL with the names and constants of the GLSL (map-renderer §3).
- **Gate**, measured by `renderer-presenter` in wave 2 and by the user on real machines: 1080p, at least 45 fps while orbiting
  and at most 35 ms more latency than the C#. `renderer-native-surface` is built only if a platform fails it.

## 10. Input, text, themes

**Text fields** apply when left (Enter, Tab, click elsewhere), not on Escape and not when the click is on Cancel. All text
entry uses the kit's `TextField` and `NumberField`; a bare `<input>` in an editor is a review error. **Tried** in Chromium: all
five ways of leaving a field.

```svelte
let draft = $state<string>()        // undefined: not being edited, so the field follows `value`
let cancelled = false
function leave() {                  // onblur
  const text = draft
  draft = undefined
  if (!cancelled && text !== undefined && text !== value) oncommit(text)
  cancelled = false
}
function key(e: KeyboardEvent) {
  if (e.isComposing) return         // Enter that ends an IME composition
  if (e.key === 'Escape') { cancelled = true; e.stopPropagation(); e.currentTarget.blur() }
  if (e.key === 'Enter' && !multiline) e.currentTarget.blur()
}
// On document, capture phase: runs before blur. relatedTarget is no use, WebKit doesn't focus buttons
function press(e: PointerEvent) { if (draft !== undefined && e.target.closest?.('[data-cancel]')) cancelled = true }
```

`oncommit` closes over the object's id when editing starts, so a click that selects another row still edits the first. A field
being edited is not overwritten by an event. Closing a panel or window blurs it first, and `call` finishes pending edits before
a save or close.

**Dialogs** use the kit's `Dialog` with Apply and Cancel. With several inputs, leaving a field only updates the dialog's own
draft; Apply alone applies it, and Enter in a field doesn't.

**Keybinds** come from `Keybinds.json` and `Mousebinds.json`. One table maps Veldrid `Key` to `KeyboardEvent.code`. Panels carry
`data-focus="map/viewport"`, which gives the context. No binding without a modifier fires while typing. The webview's own
shortcuts (reload, find, zoom, print) are suppressed. Mouse look uses Pointer Lock, else Tauri's cursor grab.

**Localization.** Existing keys and files, looked up in Rust and in the page by the same rules (missing: English, then the key),
with .NET `{0}` arguments. New texts go in `tauri/assets/Localization/<language>/<package>.json`, laid over the C# files. No
literal text in components.

**Themes.** The C# theme JSON; each colour becomes a CSS variable named after its C# member (`--ImGui_MainBg`). Components use
variables only. UI scale is the root font size.

## 11. Tests without game files or launching the app

| Layer | Test | Source of truth |
|---|---|---|
| Formats | read, compare JSON, write, compare bytes | `tauri/parity` (C#, format libraries only) |
| Editor logic | command results, saved bytes, search and mass edit output | `tauri/parity-app` (C#, new): references `Smithbox.Program`, builds small projects as `Smithbox.Tests/TestProjects.cs` does |
| Settings, projects, paths | read a C# file, write it, same bytes; the `PathBuilder`, `ProjectFileLocator`, `TextUtils` goldens | `tauri/parity-app`, `Smithbox.Tests/Golden` |
| Actions | `assert_undo(project, action)` in `sb-edit`: apply, undo (bytes as before), redo (bytes as after apply), dirty state | Rust |
| Contract | bindings up to date; every command callable on an empty project without a panic | Rust |
| Components | vitest browser mode with `mockBackend({ 'param/rows': () => [...] })`; an unmocked command fails | Chromium |
| Flows | Playwright, against the mock and against `headless` with a synthetic project | Chromium |
| Renderer | small scenes on lavapipe, compared with a tolerance; shaders compile for every variant | images made by Rust, reviewed once |
| Real games | the same round trips over an installed game, `#[ignore]`, path from `SMITHBOX_GAME_DATA` | the user's machine |

- `mockBackend` is typed by `Commands`, so a mock can't drift from the backend (type-checked).
- Each package has `parity-app/Generators/<Package>.cs` and `crates/<crate>/tests/<package>.rs`. Fixtures stay under 2 MB per crate.
- Browsers: `PLAYWRIGHT_CHROMIUM` names the executable, passed through `launchOptions.executablePath`; the version Playwright
  1.66.1 looks for may not be installed.
- What tests can't show goes to the user: each pull request ends with a checklist of what to try.

## 12. Working in parallel

A package **`<area>-<name>`** in crate `ed-x` owns, and edits nothing else:

- `crates/ed-x/src/<name>/` (`<name>` with `_`; module `mod.rs` with `register`), `crates/ed-x/tests/<name>.rs` and its fixtures
- `ui/src/editors/<x>/<name>/` (`x` as in the crate, so `maptools` has its own folder), `ui/e2e/<name>.spec.ts`
- `parity/Generators/` or `parity-app/Generators/<Name>.cs`, `assets/Localization/*/<name>.json`

**`arch-scaffold`** runs first and alone. It creates every crate and module with an empty `register`, every `Cargo.toml`, the
dependencies above, `ui/` with its lockfile, `parity-app`, the test configuration, the two Tauri commands and a CI job. So
`lib.rs`, `Cargo.toml` and `package.json` have no parallel editors. A package that needs a new dependency or a change to
another's API asks the integrator.

Order of work in a package: types and commands first (so the UI side can start against the mock), then logic with tests, then
UI. Done means: `cargo test -p`, `cargo clippy`, `cargo fmt --check`, `svelte-check`, `vitest` and `prettier --check` pass for
what it owns, every feature its map lists is present or named as missing, and the user's checklist is written.

## 13. Waves

Waves are the merge order, one pull request each. Numbers are stages: a stage needs the ones before it, packages inside a
stage run side by side. The order was checked by script: every package once, none before something it needs. A package that
needs only format crates may start early.

**Wave 0: Formats, being ported already** (18). *Tauri 3: map, FX and remaining file formats*

1. map-msb-core, map-fmt-nav, map-fmt-light, map-fmt-misc, visual-fmt-fxr3, visual-fmt-ffxdlse, visual-fmt-fxr1, visual-fmt-gfx, visual-fmt-facegen, visual-fmt-sidecar, script-mqb-format, havok-fmt-misc
2. map-msb-nr, map-msb-ac6, map-msb-sdt-ds3, map-msb-bb-des-ds1, map-msb-ds2, map-msb-dbnt

**Wave 1: Foundation and Param Editor** (16). *Tauri 3: foundation, app shell and Param Editor*

1. arch-scaffold
2. core-vfs, core-settings, core-ui-kit
3. core-project-model
4. core-save-undo, param-assets
5. core-app-host, core-props, param-bank
6. core-shell-ui, param-edit-core
7. core-project-ui, param-search-engine
8. param-ui-shell-lists
9. param-ui-fields

**Wave 2: Engines, services and renderer core** (41). *Tauri 3: engines, shared services and renderer core*

1. visual-texture-codec, visual-fx-model, visual-fbx, script-esd-dlse-edd, script-lua50-compiler, script-luadec-core, script-sound-formats, havok-anim-codec, havok-geometry-read, maptools-recast, core-code-editor, core-reference-helpers, core-preferences-ui, core-metadata-ui, core-game-link, core-game-read-formats, core-mcp-host, script-text-core, renderer-gpu-core, renderer-math-camera, renderer-locators, renderer-material-definitions
2. visual-fx-runtime, script-luadec-passes, havok-geometry-build, core-game-read-havok, renderer-presenter, renderer-undo-selection, renderer-textures, renderer-scene-core, renderer-animation-data
3. script-luadec-hks, script-lua-lang, maptools-nav-model, maptools-collision-geometry, renderer-resources, renderer-scene-pipeline
4. maptools-nav-rules
5. maptools-nav-nvm, maptools-nav-ngp, maptools-nav-generate

**Wave 3: Editor backends, param tools and the first viewport** (55). *Tauri 3: editor backends, param tools and first viewport*

1. param-references, param-mass-edit-engine, param-ui-tables, param-finders-compare, param-data-transfer, param-delta-patcher, param-upgrader, param-ac-assembly, param-reloader, core-composition, script-emevd-core, script-esd-core, script-tae-data, script-gparam-core, script-cutscene-core, script-sound-backend, script-lua-sim, visual-material-core, visual-texture-core, visual-fx-core, visual-model-core, visual-facegen-core, visual-projectile-sim, havok-doc-model, havok-bhv-backend, havok-anim-clip, map-meta, renderer-flver-geometry, renderer-flver-materials, renderer-shaders-basic, renderer-lighting
2. param-ui-mass-edit, param-weapon-generator, script-tae-edit, visual-fx-edits, visual-model-edits, havok-bank, havok-anim-session, map-session, renderer-mesh-proxies, renderer-shaders-flver-base
3. havok-behavior-core, map-ds2-generators, map-placement-rules, map-actions, havok-break-data, maptools-collision-world, map-companion-banks, map-havok-banks, renderer-debug-primitives
4. havok-behavior-ops, map-check-search, renderer-gizmos-grids
5. renderer-viewport-host
6. renderer-viewport-ui

**Wave 4: Editor interfaces and the rest of the renderer** (67). *Tauri 3: editor interfaces and full renderer*

1. core-file-browser, core-event-flags, script-text-ui, script-text-merge, script-emevd-ui, script-tae-ui-lists, script-lua-editor, script-gparam-ui, script-sound-ui, visual-material-ui, visual-texture-ui, visual-texture-layout, visual-model-ui-lists, visual-fx-ui-list, visual-fx-ui-tree, visual-facegen-ui, havok-editor-ui, havok-bhv-ui, havok-anim-editor-ui, map-shell-ui, param-row-name-generator, renderer-animation, renderer-collision-navmesh, renderer-shadows-depth, renderer-post-tonemap, renderer-fx, renderer-shaders-flver-surfaces, renderer-preview-capture
2. script-text-tools, script-emevd-code-tools, script-esd-ui, script-tae-ui-timeline, script-tae-massedit-ui, script-gparam-search-massedit, script-gparam-transfer, visual-texture-gfx-ui, visual-model-ui-props, visual-model-check-diff, visual-model-search-massedit, visual-model-transfer-export, havok-properties-ui, havok-behavior-views-ui, havok-behavior-tools, havok-anim-tools-ui, havok-anim-fbx, map-list-ui, map-content-ui, map-properties-ui, map-data-ui, maptools-query-massedit, maptools-create-prefab, maptools-list-files, maptools-obj-export, maptools-display-groups, param-map-links, renderer-post-screenspace, renderer-fog, renderer-icons
3. script-esd-code, script-cutscene-ui, havok-behavior-actions-ui, havok-behavior-scripts, havok-anim-timeline-ui, maptools-actions-selection, maptools-asset-transfer, maptools-world-map
4. havok-node-graph

**Wave 5: Everything with a viewport, map and model tools** (34). *Tauri 3: viewport editors, map and model tools*

1. map-scene, visual-model-scene, visual-fx-viewport, visual-facegen-viewport, script-tae-playback, havok-behavior-viewer, havok-anim-viewport, core-preview-tools
2. map-lighting, visual-projectile-ui, script-tae-effects-combo, script-cutscene-viewport, maptools-transform, maptools-visibility-overlays, maptools-nav-ui-view, maptools-collision-ui, maptools-edge-walls, maptools-forbidden-regions, maptools-first-person-ui, maptools-asset-variant, visual-model-collision, visual-model-snapshots
3. renderer-rendering-tool, script-gparam-viewport, script-lua-viewport, maptools-nav-ui-edit, maptools-collision-create, maptools-live-preview, maptools-browsers-validation, visual-model-edge-grass, visual-model-preview-tools
4. maptools-nav-ui-nvm, maptools-nav-ui-ngp, maptools-light-shell

**Wave 6: Merges, running game, servers, game ports, release** (25). *Tauri 3: merges, reloaders, servers, game ports and release*

1. param-merge, script-emevd-merge, script-esd-merge, script-tae-merge, script-gparam-merge, visual-fx-merge, visual-material-merge, havok-behavior-merge, maptools-port-core, visual-character-scale, script-text-reloader, script-gparam-reloader, visual-material-reloader, visual-fx-reloader, visual-scaleform-reloader, core-mcp-tools-data, core-mcp-tools-scripts, core-mcp-tools-scene, core-soapstone, core-updater-release, havok-dev-tools, renderer-native-surface
2. param-merge-full-mod, maptools-port-ds3, maptools-port-ernr

## 14. Merged, added and dropped

The maps name 257 packages. 253 are in the waves, 4 are merged; none is dropped. 3 are new, which makes 256.

| Merged | Into | Why |
|---|---|---|
| script-code-editor | core-code-editor | the same files, listed twice |
| param-settings | core-settings (keys), core-preferences-ui (page) | those two own all settings files |
| core-entity-base | map-session (data, `PropFinderUtil`, `MsbEntityIds`), map-scene (`PlacementEntity`), visual-model-core (`ModelEntity`), script-tae-playback (`TimeActModelEntity`) | no universal entity class in Rust: each document has its own ids, `sb-fields` gives the common access |
| core-entity-msb | map-scene (display), map-session (entity names) | the same reason |

**Added**: `arch-scaffold` (§12); `core-props` (§8), so four editors don't each write a property grid; `visual-model-scene`,
the viewport half of visual-model-ui-lists and visual-model-core (`ModelViewportView`, `ModelViewportFilters`, the drawing part of `ModelUniverse`),
so the model lists don't wait for the renderer.

**Split differently from the maps.** map-shell-ui leaves `MapViewportView` and `MapViewportHandler` to map-scene.
param-ui-fields ships without references; param-references adds them as decorations. script-esd-dlse-edd is only
`EsdDlseConvert` and `EsdBinderEntries`. script-text-merge builds the merge panel the other merges use.

**One owner for shared files**: `PathBuilder` renderer-locators; `ParamLocator` param-assets; `StructParam` param-bank; the BHV
format havok-bhv-backend; `AcDesign` param-ac-assembly; `R/FX` and its shaders renderer-fx; shoebox layouts visual-texture-layout.

## 15. Risks

1. Tauri 3 is an alpha. It is pinned and confined to `app`; the contract would survive a move to another host.
2. Frame delivery isn't measured on WebView2 or with a real GPU. The gate is in wave 2, before anything builds on it.
3. No game files here: whole-file parity and the look of the viewport depend on the user's machine and checklists.
4. `sb-fields` isn't merged yet; the property contract was tried against its working copy.
5. Text fields and pointer lock were tried in Chromium only, not in WebKitGTK or WebView2.
6. Waves 3 and 4 are large for one pull request each. Splitting them by editor is safe, but it's the user's rule to change.
7. Two programs writing the same settings: re-reading narrows the race, it doesn't remove it.
8. BC texture encoding can't match the C# encoder byte for byte, and Oodle needs the game's DLL.
9. HKS scripts can be decompiled but not compiled, so their fixtures need sample files.
10. `/Claude` is git-ignored, so these documents aren't in the pull requests agents work from; hand them over explicitly.
