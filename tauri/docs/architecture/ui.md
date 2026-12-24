# Architecture: UI, properties, input, text and themes

Sections 3, 8 and 10 of [architecture.md](../architecture.md).

## 3. UI

**Why Svelte.** Grids with thousands of cells, drags and timelines need updates that touch one node; Svelte 5 does that
without memo rules that many parallel authors would each get wrong. The heavy parts (dockview, CodeMirror, virtual-core)
are framework-neutral, so little depends on the choice. React is the alternative with the larger ecosystem; Solid 2 is a new
major version. Versions on npm, checked: svelte 5.63.0, vite 8.4.5, @sveltejs/vite-plugin-svelte 7.4.0, vitest and
@vitest/browser-playwright 5.1.2, vitest-browser-svelte 3.1.0, @playwright/test 1.66.1, svelte-check 4.8.2, prettier 3.10.3
with prettier-plugin-svelte 4.2.0, @tauri-apps/api 3.0.0-alpha.4 (tag `next`), dockview-core 8.11.1,
@tanstack/virtual-core 3.22.2, @codemirror/state 6.7.6, view 6.44.4 and commands 6.11.2, @xyflow/svelte 2.1.0, elkjs 0.12.2, uplot 1.6.32.
**Pin TypeScript 6.0.3**: svelte-check fails with 7.1.2. No ESLint: svelte-check and prettier are the gate.
These are pinned exactly in `ui/package.json`, with @types/node 22.20.8 and pnpm 10.28.0.
Icons use the C# program's own `Fonts/forkawesome-webfont.ttf` (the npm package is deprecated); `$fonts` is that folder and
`$lib` is `src/lib`. A sparse checkout needs `src/Smithbox.Data/Assets/Fonts` as soon as something imports from it.

```
tauri/ui/src/
  bindings/<crate>/<module>.ts   generated, committed, never edited (§4.3)    the module's package
  lib/api/                   calls, events, resource, tasks, platform, mock     arch-scaffold
  e2e/                       the test page of arch-scaffold (e2e.html)          arch-scaffold
  lib/kit/                   inputs, dialogs, menus, virtual list, trees, drag core-ui-kit
  lib/settings/              the program's settings, to show and to change      renderer-viewport-ui
  lib/shell/                 rail, docking, menus, shortcuts, log              core-shell-ui
  lib/props/                 PropertyGrid                                      core-props
  lib/game-link/             state and actions of the running game, for tools  core-game-link
  lib/references/            the box to pick a row, alias or option from       core-reference-helpers
  lib/code-editor/           script editor, long text                          core-code-editor
  lib/script-window/         a whole script, applied when it is left           script-esd-code
  lib/timeline/              time axis, zoom, playhead, bars                   core-timeline
  lib/viewport/canvas/       canvas, frames, pointer and key input             renderer-presenter
  lib/viewport/panels/       camera and view settings around the canvas        renderer-viewport-ui
  editors/<editor>/<package>/panels.ts, *.svelte, *.test.ts
tauri/ui/e2e/<package>.spec.ts
```

`pnpm build:e2e` builds every `*.html` in `ui/`, so a package can have a page of its own, such as `gallery.html`. `pnpm build`, which
the program ships, has only `index.html`.

The shell finds panels with `import.meta.glob('/src/editors/*/*/panels.ts')` and their components load lazily, so adding a
panel edits no shared file and each editor is its own chunk.

```ts
export default definePanels({
  'param/rows': { title: 'PARAM_ROWS', dock: 'left', load: () => import('./RowList.svelte') },
})
```

**Tools.** `defineTools` in `panels.ts` adds a page to the editor's Tools panel. One that is only for some games has
`available: (api) => Promise<boolean>`, which asks Rust, so that the rule is in one place. The shell asks each time the editor
is shown. After a no, or a failure, the tool isn't in the list and `openTool` returns false. A shortcut that opens a tool gives that
back, `run: () => openTool('param/x')`, and so leaves its key to the next one that fits.

**An editor's own menus**, such as Tools, come from `defineMenus` in the packages that have something to put there. Those with the same label
are one menu, with a line between the parts, in the order in which the packages defined them.

**A notice** is what the user has to know as long as it is so, such as params that are older than the game. An editor puts it after its
menus with `defineMenus({ editor: 'param', notice: () => import('./Notice.svelte') })`: a component that shows one line, or nothing. It gets the
project with `useProject()` and follows it with a `resource`, as a panel does. For what happened once there is the log.

**Shared components with a page of their own:** the [script editor and the field for long text](code-editor.md), and the
[timeline](timeline.md). Read them before you use one.

**State in the page.** Two kinds only: `resource(...)`, a cached query result fetched again when an event says its document
changed, and `$state` for what nobody else cares about (scroll, open nodes, column widths). Never a second copy of document
data. If a tool, the viewport or MCP could need it (selection, filters, the active view), it lives in Rust.
Docking is dockview-core, several views per editor. The layout is saved in a file of its own, not `imgui.ini`.
Each open project has its own set of panels. The shell puts them in `<ProjectScope project={id}>`, and `useProject()` in a panel gives
the commands of that project for as long as the panel lives.

**Dragging.** On Windows, HTML5 drag and drop doesn't work in a Tauri window by default, because Tauri takes over WebView2's drop
handler. No Chromium test shows this. So:

- the main window is made with `disable_drag_drop_handler()` (nothing in the C# program accepts dropped files);
- dockview gets `dndStrategy: 'pointer'`;
- everything else (list order, event blocks, bones) uses the kit's `drag` helper, which works on pointer events. The HTML5
  `draggable` attribute is a review error.

**The window** is made in Rust, in `app`, with what §9 needs for the frame socket. It shows no page but its own, has the webview's
own shortcuts off (`browser_accelerator_keys(false)`, WebView2 only) and lets sound play without a click. core-app-host adds the handler
that asks about unsaved files before it closes (the event `close-requested`, or boxes of the system when the page is silent). On macOS the default menu's Quit ends the program without asking, so `app` turns that menu off
(`enable_macos_default_menu(false)`) and adds its own, whose Quit runs the same question. Quit from the Dock and logging out
can't be stopped until tao handles `applicationShouldTerminate:`; `RunEvent::Exit` then writes unsaved files to `.recovery`.

## 8. Properties

One contract for params, map entities, Havok objects, FLVER, materials, FX, events, lights. Text fields, reference jumps,
colour pickers, "modified" marks, copy path and multi-edit are written once, in `core-props`. The types compile and
text was parsed and set through `sb-fields`; the one provider so far is in the tests of core-props. `sb-contract/src/props.rs` has all of it; this is the outline.

```rust
pub trait PropertyProvider: Send + Sync {
    fn rows(&self, project: &Project, target: &Target, open: &[String]) -> Result<Vec<PropertyRow>>;
    /// The one action for this edit on every object of the target, `None` if they have that value. Checks it; changes nothing
    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>>;
    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>>;     // when the grid must ask again
    fn columns(&self, ..) -> Result<Vec<PropertyColumn>>;                         // one unless it is overridden
    fn options(&self, project: &Project, name: &str) -> Result<Vec<Choice>>;      // for `Options::Named`
}
pub struct Target { pub source: String, pub objects: Vec<u32>, pub view: Option<u32> }     // view: when the rows depend on it; "map/entity", "param/row", "hkx/object"
pub struct PropertyRow {
    pub path: String,             // sb-fields path: "EntityData.EntityID", "EntityGroupIDs[3]"
    pub name: String,             // the C# name, for search, mass edit and copying
    pub label: String, pub help: String, pub depth: u8,
    pub widget: Widget,           // Text Number Bool Enum Flags Vector Color Bytes Group List Custom
    pub cells: Vec<Cell>,         // one per column: project, vanilla, comparison
    pub read_only: bool, pub children: u32,
    pub decorations: Vec<Decoration>,   // Label Hint Warning Reference IsReference Menu Action Pick Search Custom
}
pub enum Options { Inline(Vec<Choice>), Named(String) }    // of Enum and Flags. Named: a long list, fetched once
pub struct Cell { pub text: Vec<String>, pub mixed: bool, pub differs: bool, pub conflict: bool }     // vectors have several parts
pub enum PropertyEdit {
    Set { path, text: Vec<Option<String>> },    // null: leave this part, as in a vector with mixed values
    Step { path, part, steps },                 // a drag, counted from its start
    Insert { path, index }, Remove { path, index }, Revert { path },
}
```

A cell without text means that its column has no such object or field.

- Editors register a provider per `source`; `props/rows`, `props/edit`, `props/live` and `props/options` are the only
  commands, and `<PropertyGrid {target} {history} />` the only view. An editor adds decorations through a
  `Decorator` trait and special rows with `Custom`, whose component it registers by name.
- A field whose value leads somewhere (a param row, an effect, a sound, a talk script, an animation, an alias, a project enum)
  gets its decorations from `reference_helpers::add(project, row, &link, &value)` in `sb-core`, in every editor. The editor
  that has what the values lead to registers a `reference_helpers::Resolver` with `r.service`. The grid shows where the value
  leads, goes there, also by Ctrl+click on the value and with Shift in a new view, and opens the list to pick another one.
  A grid with such fields asks again after each `doc-changed` of its project, so a resolver sends one when it has read more.
- `rows` returns closed groups with a child count; the grid sends the paths of the groups that are not as they start. Metadata (labels, help, order,
  hidden, enums) is applied in the provider, using the C# names and files.
- Text is parsed with `FieldType::parse`, which gives the message shown under the field. Numbers accept what the C# accepts.
  The page never does arithmetic on values: a drag sends `Step`, Rust adds the steps.
- Plain structs get access from `sb_fields::fields!`. Param rows and Havok objects implement `sb_fields::Object` with a
  descriptor built at run time. Search, diff and mass edit use `walk` and `diff` on the same trait.
- `sb-fields` keeps its own `Value`; `sb-params::Value` converts at the edge.

**What a target points at.** `objects` are project-wide ids (§4.6), so no document is needed beside them, and a selection across
several maps is one target. Something inside an object that has no id of its own, such as an inline Havok record, is reached
by `path`. An id that no longer exists gives `NotFound`, and the grid closes the target.

`props/live` shows a value while it is dragged or picked (`project.live`, §5.1). Letting go sends `props/edit`; Escape sends
`live/cancel`.

## 10. Input, text, themes

**Text fields** apply when left (Enter, Tab, click elsewhere), not on Escape and not when the click is on Cancel. All text
entry uses the kit's `TextField` and `NumberField`; a bare `<input>` in an editor is a review error. **Tried** in Chromium: all
five ways of leaving a field, and a selection that changes while typing.

The selection lives in Rust and can change without the field losing focus: from the viewport, MCP or a link. So a field gets its
`target` as a prop, keeps the one it had when typing began, and hands that back.

```svelte
let { value, target, oncommit } = $props()   // oncommit(text, target)
let edit = $state<{ text: string; start: string; target: T }>()   // undefined: the field follows `value`
let cancelled = false
function input(text: string) { edit = edit ? { ...edit, text } : { text, start: value, target } }
function leave() {                  // onblur, and onDestroy: WebKit sends no blur when a field is removed
  const done = edit
  edit = undefined
  if (!cancelled && done && done.text !== done.start) oncommit(done.text, done.target)
  cancelled = false
}
function key(e: KeyboardEvent) {
  if (e.isComposing) return         // Enter that ends an IME composition
  if (e.key === 'Escape') { cancelled = true; e.stopPropagation(); e.currentTarget.blur() }
  if (e.key === 'Enter' && !multiline) e.currentTarget.blur()
}
// On document, capture phase: runs before blur. relatedTarget is no use, WebKit doesn't focus buttons
function press(e: PointerEvent) { if (edit && e.target.closest?.('[data-cancel]')) cancelled = true }
```

- An inline arrow as `oncommit` that reads the current id is wrong: it reads the id when it is called. Use the `target` it gets.
- A field being edited is not overwritten by an event. The virtual list keeps the row being edited mounted.
- Closing a panel or window blurs it first, and `call` finishes pending edits before a save or close.
- core-ui-kit's tests include: a selection event while typing, a list that selects on pointer down, a field removed while typing.

**Search boxes are the one exception.** `SearchField` sends its text while typing, after 150 ms without a key, and drops answers
to older text. It has the C# exact toggle, the error outline and the focus shortcut. Escape clears it. The filter is state in
Rust, so MCP and tools set it with the same command.

**Dialogs** use the kit's `Dialog` with Apply and Cancel. With several inputs, leaving a field only updates the dialog's own
draft; Apply alone applies it, and Enter in a field doesn't.

**Shortcuts** come from `Keybinds.json` and `Mousebinds.json`. One table maps Veldrid `Key` to `KeyboardEvent.code`. Panels carry
`data-focus="map/viewport"`, which gives the context. The webview's own shortcuts (reload, find, zoom, print) are suppressed.

- **While a text field, code editor or IME composition has focus, no shortcut acts**, with or without Ctrl or Alt. Otherwise
  Ctrl+V, Ctrl+Z, Ctrl+A and Ctrl+D in a field would act on rows and files.
- The exceptions are actions marked `whileTyping`: `Save` (which applies the field first) and `Toggle_Tools_Menu`. This is what the
  C# checks before it looks at `WantTextInput`. A package may mark more only where the C# does the same.
- The mark is on the action, after the user's own bindings are applied, not on the keys. Search fields count as text fields.
- A dialog blocks the shortcuts of what is behind it.
- Test every default edit binding with a focused field.

**Mouse look**, per platform:

| | How |
|---|---|
| Windows, Linux | Pointer Lock. If Windows refuses it, move the cursor back to the middle each frame with `set_cursor_position` |
| macOS | Pointer Lock is always refused. Tauri's cursor grab with a hidden cursor, which detaches the mouse there |

Tauri's grab only keeps the cursor inside the window on Windows, and does nothing on Linux while returning `Ok`. The viewport
shows an error if no way works.

**Localization.** Existing keys and files, looked up in Rust and in the page by the same rules (missing: English, then the key),
with .NET `{0}` arguments. New texts go in `tauri/assets/Localization/<language>/<package>.json`, laid over the C# files
(in the package: `Assets/Tauri/Localization`, §7). No
literal text in components.

**Themes.** The C# theme JSON; each colour becomes a CSS variable named after its C# member (`--ImGui_MainBg`). Components use
variables only. UI scale is the root font size.

