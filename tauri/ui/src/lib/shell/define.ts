/**
 * What editors register. The shell finds it in `src/editors/<editor>/<package>/panels.ts`; nothing of an editor is loaded
 * before it is shown.
 */
import { getContext, onDestroy, untrack, type Component } from 'svelte'
import { SvelteMap } from 'svelte/reactivity'
import type { HistoryId, ProjectApi } from '$lib/api'
import type { IconName, MenuItem } from '$lib/kit'
import type { KeybindId } from '../../bindings/sb-settings/settings'

type Load = () => Promise<{ default: Component<Record<string, never>> }>

export interface Panel {
  /** The key of its name. */
  title: string
  /** Where it is until the user moves it. Panels of one side are beside each other, in the order they are defined. */
  dock?: 'left' | 'center' | 'right' | 'bottom'
  load: Load
  /** The share of the editor it begins with, from 0 to 1. Without it 0.2, and 0.3 at the bottom. Of its height with `below`. */
  size?: number
  /** The id of a panel that it begins behind, as another tab. */
  behind?: string
  /** The id of a panel that it begins under, in the same column. */
  below?: string
  /** False: only after the user or `openPanel` opens it. */
  open?: boolean
  /** False: without a way to close it. */
  closable?: boolean
  /** One for all views, showing the active one. The others are there once for each view. */
  shared?: boolean
  /** The numbers of the games that it is for. The View menu of a project of another game doesn't have it. */
  games?: readonly number[]
}

export interface Tool {
  /** Earlier command links that open this same tool. */
  aliases?: readonly string[]
  /** The key of its name. */
  title: string
  /** The key of the heading it is under: `EDITOR_ToolCategory_Data`. */
  category?: string
  load: Load
  /**
   * Whether the project has it, for one that is only for some games. It is asked each time the editor is shown. After a no,
   * or a failure, the tool isn't in the list, and `openTool` does nothing and returns false: a shortcut that gives this back
   * leaves its key to the next that fits.
   */
  available?: (api: ProjectApi) => Promise<boolean>
}

/**
 * Lies over whatever editor is shown, such as a window of its own that isn't in the way. It is there once for the project that
 * is shown, from when that opens, and gets it with `useProject()`. It decides by itself when there is something to see.
 *
 * The editor below goes on: an overlay doesn't take the focus when it appears, and shortcuts stay with the panel that had the
 * keyboard last, also after a click into the overlay.
 */
export interface Overlay {
  load: Load
}

/** What a shortcut or a menu is about: the active editor with its active view. */
export interface Context {
  /** Undefined in the Project and the Settings Editor. */
  api: ProjectApi | undefined
  editor: string
  view: number
  history: HistoryId
}

export interface Shortcut {
  id: KeybindId
  /**
   * Where the focus has to be: a panel (`param/rows`), something in one that has its own `data-focus` (`map/viewport`), or
   * a whole editor (`param`). Left out: everywhere.
   */
  context?: string | readonly string[]
  /** Also while a text has the focus, a search included. Only where the C# program does the same. */
  whileTyping?: boolean
  /** Again and again while the key is held. */
  repeat?: boolean | (() => boolean)
  /** False: it wasn't for this one, and the next that fits is asked. A failure is shown to the user. */
  run: (context: Context) => unknown
}

/** How an editor with several views opens and closes them. Without this it has the one view 0. */
export interface Views {
  /** Those that are open, as after the page was loaded again. */
  list?: (api: ProjectApi) => Promise<number[]>
  open: (api: ProjectApi) => Promise<number>
  /** Recreate an extra saved slot without activating it over an incoming link. */
  restore?: (api: ProjectApi) => Promise<number>
  close: (api: ProjectApi, view: number) => Promise<unknown>
  /** The user went to another view. */
  onactive?: (api: ProjectApi, view: number) => unknown
  /** All views share the undo history of view 0, instead of each having its own. */
  sharedHistory?: boolean
}

export interface Menus {
  editor: string
  /** After what the shell puts into these menus: saving; undo and redo; views and panels. */
  file?: (context: Context) => MenuItem[]
  edit?: (context: Context) => MenuItem[]
  view?: (context: Context) => MenuItem[]
  /** Menus of its own, after View. `label` is a key. What several packages define under one label becomes one menu. */
  more?: { label: string; items: (context: Context) => MenuItem[] }[]
  /**
   * What the user has to know as long as it is so, after the menus: a component that shows one line of text, or nothing. It
   * is there while the editor is shown, once for each project, and gets that with `useProject()`.
   */
  notice?: Load
}

export interface EditorInfo {
  id: string
  /** The key of its name. */
  title: string
  icon: IconName
  category: string
}

/**
 * Asked before a save that the user starts writes what an editor has unsaved, for what the user has to decide first. A null
 * view stands for everything unsaved in the project. False: nothing is saved. `isClosing` when the project or the program is
 * being closed, which a window beside the editor would only be in the way of.
 */
export type SaveCheck = (api: ProjectApi, view: number | null, isClosing: boolean) => Promise<boolean>

const editorOf = (id: string) => id.slice(0, id.indexOf('/'))

export const panels = new SvelteMap<string, Panel>()
export const tools = new SvelteMap<string, Tool>()
export const overlays = new SvelteMap<string, Overlay>()
export const views = new SvelteMap<string, Views>()
export const histories = new Map<string, HistoryId>()
export const pages = new Map<string, { pages: string; games: readonly number[] }>()
export const saveChecks = new Map<string, SaveCheck>()
export const menus = new SvelteMap<symbol, Menus & { owner?: PanelScope }>()
export const shortcuts = new Map<symbol, Shortcut & { owner?: PanelScope }>()

/** Which panel a component is in. The shell's own. */
export interface PanelScope {
  /** Whether it is in the editor on screen and belongs to its active view. */
  readonly current: boolean
}
export const PANEL = Symbol('panel')

/** Under which name an editor has its pages for a game: `definePages`. */
export function pagesOf(editor: string, game: number | undefined): string {
  const other = pages.get(editor)
  return other && game !== undefined && other.games.includes(game) ? other.pages : editor
}
const isPagesOf = (editor: string, name: string) => name === editor || pages.get(editor)?.pages === name
/** The editor that has a panel or a tool. */
export function editorOfPanel(id: string): string {
  const name = editorOf(id)
  return [...pages.keys()].find((editor) => isPagesOf(editor, name)) ?? name
}

export const panelsOf = (editor: string) => [...panels].filter(([id]) => editorOf(id) === editor)
/** Also those that a project doesn't have; `shell.toolsOf` leaves them out. */
export const toolsOf = (editor: string) => [...tools].filter(([id]) => editorOf(id) === editor)
/** Resolve saved links without showing a second entry in the Tools panel. */
export function toolId(id: string): string | undefined {
  if (tools.has(id)) return id
  return [...tools].find(([, tool]) => tool.aliases?.includes(id))?.[0]
}

/** The panel that the tools of an editor are in. The shell makes it. */
export const toolsPanel = (editor: string) => `${editor}/tools`

function check(ids: string[]) {
  for (const id of ids) if (!/^[a-z]+\/[a-z0-9-]+$/.test(id)) throw new Error(`"${id}" isn't <editor>/<name>`)
}

/** Ids are `<editor>/<name>`. Use it as the default export of a `panels.ts`. */
export function definePanels<const T extends Record<string, Panel>>(add: T): T {
  check(Object.keys(add))
  for (const [id, panel] of Object.entries(add)) panels.set(id, panel)
  return add
}

/** The Tools panel, for an editor that wants it elsewhere than at the right: as `<editor>/tools` in its panels. */
export const toolsIn = (place: Pick<Panel, 'size' | 'behind' | 'below'>): Panel => ({
  title: 'EDITOR_Menubar_Header_Tools',
  dock: 'right',
  shared: true,
  load: () => import('./ToolsPanel.svelte') as unknown as ReturnType<Load>,
  ...place,
})

/** Pages of the editor's Tools panel. They follow the active view. */
export function defineTools<const T extends Record<string, Tool>>(add: T): T {
  check(Object.keys(add))
  for (const [id, tool] of Object.entries(add)) {
    tools.set(id, tool)
    const panel = toolsPanel(editorOf(id))
    if (!panels.has(panel)) panels.set(panel, toolsIn({ size: 0.28 }))
  }
  return add
}

/** Ids are `<editor>/<name>`, of the package they come from. */
export function defineOverlays<const T extends Record<string, Overlay>>(add: T): T {
  check(Object.keys(add))
  for (const [id, overlay] of Object.entries(add)) overlays.set(id, overlay)
  return add
}

/**
 * For some games an editor is another one, with panels, tools, views and a layout of its own. Those are defined under the name
 * `other`: `<other>/<name>`. For Rust, in links and in menus it is the same editor.
 */
export function definePages(editor: string, other: string, games: readonly number[]) {
  pages.set(editor, { pages: other, games })
}

/** Undo and redo of this editor are for another history, as when it edits what belongs to another editor. */
export function defineHistory(editor: string, history: HistoryId) {
  histories.set(editor, history)
}

export function defineViews(editor: string, how: Views) {
  views.set(editor, how)
}

export function defineSaveCheck(editor: string, check: SaveCheck) {
  saveChecks.set(editor, check)
}

/**
 * In a component they act while it is there, and only for its own view. Outside of one, as in `panels.ts`, always.
 * Returns what takes them away again.
 */
export function defineShortcuts(add: readonly Shortcut[]): () => void {
  return whileMounted(shortcuts, add)
}

/** As `defineShortcuts`. The functions are asked when a menu opens and whenever what they read changes. */
export function defineMenus(add: Menus): () => void {
  return whileMounted(menus, [add])
}

function whileMounted<T extends object>(all: Map<symbol, T & { owner?: PanelScope }>, add: readonly T[]): () => void {
  const keys: symbol[] = []
  const take = () => keys.forEach((key) => all.delete(key))
  let owner: PanelScope | undefined
  try {
    owner = getContext<PanelScope | undefined>(PANEL)
    onDestroy(take)
  } catch {
    // Not in a component
  }
  untrack(() => {
    for (const one of add) {
      const key = Symbol()
      all.set(key, { ...one, owner })
      keys.push(key)
    }
  })
  return take
}
