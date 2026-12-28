/** What the whole window knows: the projects, their editors and which one is shown. Rust owns all but the last. */
import { SvelteMap } from 'svelte/reactivity'
import {
  callApp,
  onAnyEvent,
  onMissedEvents,
  projectApi,
  type ApiError,
  type EventOf,
  type OpenProjectInfo,
  type ProjectApi,
  type ProjectId,
  type SaveReport,
  type TaskId,
  type TaskInfo,
  type UnsavedFile,
} from '$lib/api'
import { finishEdits } from '$lib/kit'
import type { EditorInfo as EditorState, ListedProject } from '../../bindings/sb-core/app_host'
import type { Settings } from '../../bindings/sb-settings/settings'
import {
  editorOfPanel,
  pagesOf,
  panelsOf,
  saveChecks,
  toolId,
  toolsOf,
  toolsPanel,
  type Context,
  type EditorInfo,
  type Tool,
} from './define'
import { EditorDock } from './dock.svelte'
import { editors, inOrder, PROJECT, SETTINGS } from './editors'
import { addLine } from './log.svelte'
import { report } from './report'

/** The settings the shell follows, with the defaults of the C# program. */
const followed = {
  Interface_Editor_Rail_Text_Labels: false,
  Interface_Editor_Rail_Icon_Scale: 1,
  Interface_Editor_Rail_Order: [] as string[],
  Interface_Editor_Rail_Colors: {} as Settings['Interface_Editor_Rail_Colors'],
  Interface_Tool_Window_Dropdown_Navigation: false,
  Logger_Enable_Action_Log: true,
  Logger_Enable_Warning_Log: true,
  Logger_Action_Fade_Time: 1500,
  Logger_Warning_Fade_Time: 1500,
  Logger_Enable_Color_Fade: true,
  Logger_Enable_Log_Popups: true,
  Logger_Enable_Scope_Logging: false,
  Logger_Hide_File_Dictionary_Warnings: true,
}
type Followed = typeof followed
export const settings = $state<Followed>({ ...followed })

/** Applied at once, also when Rust is slow; its answer comes as an event. */
export function setSetting(values: Partial<Followed>) {
  Object.assign(settings, values)
  callApp('settings/set', { values }).catch((error: unknown) => {
    report(error)
    void loadSettings().catch(report)
  })
}

async function loadSettings() {
  Object.assign(settings, await callApp('settings/get', { keys: Object.keys(followed) }))
}

const PLACE = 'smithbox-editor'

class Shell {
  /** Every project of the user. */
  projects = $state.raw<ListedProject[]>([])
  open = $state.raw<OpenProjectInfo[]>([])
  selected = $state<ProjectId | null>(null)
  /** The guid of the project that is being opened. */
  loading = $state<string | null>(null)
  version = $state('')
  crashLogs = $state('')
  /** Named tasks that run. */
  tasks = $state<TaskInfo[]>([])
  logOpen = $state<'actions' | 'warnings'>()

  /**
   * The editor the user chose. It is kept when the shown project doesn't have it, so that going back to one that does shows
   * it again.
   */
  chosen = $state(PROJECT)

  readonly editorStates = new SvelteMap<ProjectId, EditorState[]>()
  readonly unsaved = new SvelteMap<ProjectId, readonly UnsavedFile[]>()
  /** Whether a project has a tool, for those that it was asked about. */
  readonly hasTool = new SvelteMap<ProjectId, ReadonlyMap<string, boolean>>()
  /** Those that were shown. They keep their state while another one is. */
  readonly docks = new SvelteMap<string, EditorDock>()

  get project(): OpenProjectInfo | undefined {
    return this.open.find((project) => project.id === this.selected)
  }

  /** The editors of the shown project, in the order of the rail. */
  get available(): EditorInfo[] {
    const states = this.selected === null ? [] : (this.editorStates.get(this.selected) ?? [])
    const shown = editors.filter(
      (editor) =>
        panelsOf(editor.id).length > 0 &&
        states.some(({ id, availability }) => id === editor.id && availability.kind === 'Available'),
    )
    return inOrder(shown, settings.Interface_Editor_Rail_Order)
  }

  stateOf(editor: string): EditorState['state'] {
    const states = this.selected === null ? undefined : this.editorStates.get(this.selected)
    return states?.find(({ id }) => id === editor)?.state ?? null
  }

  /** The editor that is shown. */
  get editor(): string {
    if (this.chosen === SETTINGS) return SETTINGS
    return this.available.some(({ id }) => id === this.chosen) ? this.chosen : PROJECT
  }

  get dock(): EditorDock | undefined {
    return this.docks.get(this.#key(this.editor))
  }

  #key(editor: string, project = this.selected) {
    return editor === PROJECT || editor === SETTINGS ? editor : `${editor}@${project}`
  }

  /** The number of the game that a project is for. */
  gameOf(project: ProjectId | null | undefined): number | undefined {
    const guid = this.open.find(({ id }) => id === project)?.guid
    return this.projects.find((listed) => listed.configuration.guid === guid)?.game
  }

  /** The name of an editor's pages for the game of a project. */
  pagesOf(editor: string, project: ProjectId | null | undefined): string {
    return pagesOf(editor, this.gameOf(project))
  }

  /** The dock of an editor, made when it is shown for the first time. */
  needDock(editor: string, project = this.selected): EditorDock | undefined {
    const own = editor === PROJECT || editor === SETTINGS
    if (!own && project === null) return undefined
    const key = this.#key(editor, project)
    let dock = this.docks.get(key)
    if (!dock) {
      dock = new EditorDock(editor, own ? undefined : projectApi(project!), this.pagesOf(editor, project))
      this.docks.set(key, dock)
    }
    return dock
  }

  unsavedIn(editor: string, project = this.selected): number {
    const files = project === null ? undefined : this.unsaved.get(project)
    return files?.filter((file) => file.editor === editor).length ?? 0
  }

  /** The tools of an editor that a project has. None until that is known of all, so that the first one isn't another soon. */
  toolsOf(editor: string, project: ProjectId | undefined): [string, Tool][] {
    const all = toolsOf(this.pagesOf(editor, project))
    const known = project === undefined ? undefined : this.hasTool.get(project)
    if (all.some(([id, tool]) => tool.available && !known?.has(id))) return []
    return all.filter(([id]) => known?.get(id) !== false)
  }

  /** Asks a project which tools of an editor it has. */
  async askTools(editor: string, project: ProjectId) {
    const ask = async ([id, { available }]: [string, Tool]) => {
      if (!available) return
      let is = false
      let failure: unknown
      try {
        is = await available(projectApi(project))
      } catch (error) {
        failure = error
      }
      // Closed meanwhile
      if (!this.open.some(({ id }) => id === project)) return
      if (failure) report(failure)
      this.hasTool.set(project, new Map(this.hasTool.get(project)).set(id, is))
    }
    await Promise.all(toolsOf(this.pagesOf(editor, project)).map(ask))
  }

  /** Shows an editor. False when the shown project doesn't have it. */
  activate(editor: string): boolean {
    if (editor !== PROJECT && editor !== SETTINGS && !this.available.some(({ id }) => id === editor)) return false
    if (this.#selecting) this.#selecting.editor = undefined
    this.chosen = editor
    try {
      sessionStorage.setItem(PLACE, editor)
    } catch {
      // Only so that a page that is loaded again comes back here
    }
    return true
  }

  #selecting: { project: ProjectId; editor: string | undefined; confirmed: boolean } | undefined

  select(project: ProjectId) {
    return this.#show(project)
  }

  async #show(project: ProjectId, editor?: string) {
    const request = { project, editor, confirmed: false }
    // A later choice of editor cancels the link's focus. A later choice of project
    // replaces the whole request, even when returning to the project still on screen.
    if (project !== this.selected || this.#selecting) {
      finishEdits()
      this.#selecting = request
      try {
        await callApp('project/select', { project })
        if (this.#selecting !== request) return
        // The event may be late
        this.selected = project
      } finally {
        if (this.#selecting === request) this.#selecting = undefined
      }
    }
    if (request.editor && this.activate(request.editor)) this.needDock(request.editor, project)
  }

  #round = 0
  #newest: Promise<void> | undefined

  refreshProjects(): Promise<void> {
    this.#newest = this.#refresh(++this.#round)
    return this.#newest
  }

  async #refresh(round: number): Promise<void> {
    const list = await callApp('project/list')
    // An older answer may lack a project that was opened meanwhile, whose panels would go
    if (round !== this.#round) return this.#newest
    this.projects = list.projects
    this.loading = list.loading
    this.#setOpen(list.open, list.selected)
    await Promise.all(list.open.map((project) => this.#refreshProject(project.id, round)))
  }

  #setOpen(open: OpenProjectInfo[], selected: ProjectId | null) {
    const pending = this.#selecting
    if (pending) {
      // Events can arrive before project/select returns. Once its selection has been seen,
      // a different selection supersedes it even when the original project stays open.
      const loaded = open.some(({ id, state }) => id === pending.project && state === 'Loaded')
      if (!loaded || (pending.confirmed && selected !== pending.project)) this.#selecting = undefined
      else if (selected === pending.project) pending.confirmed = true
    }
    this.open = open
    this.selected = selected
    const there = new Set(open.map((project) => project.id))
    for (const map of [this.editorStates, this.unsaved, this.hasTool]) {
      for (const id of [...map.keys()]) if (!there.has(id)) map.delete(id)
    }
    for (const [key, dock] of [...this.docks]) {
      if (dock.api && !there.has(dock.api.id)) this.docks.delete(key)
    }
  }

  async #refreshProject(id: ProjectId, round: number) {
    const api = projectApi(id)
    const before = this.unsaved.get(id)
    try {
      const [states, unsaved] = await Promise.all([api.call('project/editors'), api.call('files/unsaved')])
      if (round !== this.#round || !this.open.some((project) => project.id === id)) return
      this.editorStates.set(id, states)
      // Unless an event has brought newer ones
      if (this.unsaved.get(id) === before) this.unsaved.set(id, unsaved.files)
    } catch (error) {
      // Closed meanwhile
      if ((error as ApiError).code !== 'NotFound') throw error
    }
  }

  #task(info: TaskInfo) {
    const at = this.tasks.findIndex((task) => task.id === info.id)
    const runs = info.state === 'Running' || info.state === 'Waiting'
    if (!runs || !info.title) {
      if (at >= 0) this.tasks.splice(at, 1)
    } else if (at >= 0) this.tasks[at] = info
    else this.tasks.push(info)
  }

  async #refreshTasks() {
    const tasks = await callApp('task/list')
    this.tasks = tasks.filter((task) => task.title && (task.state === 'Running' || task.state === 'Waiting'))
  }

  cancelTask(task: TaskId) {
    callApp('task/cancel', { task }).catch((error: ApiError) => {
      if (error.code !== 'NotFound') report(error)
    })
  }

  #navigate({ project, command }: EventOf<'navigate'>) {
    this.#show(project, command.split('/')[0]!).catch(report)
  }

  /** Everything there is, and what changes from now on. */
  async start(): Promise<() => void> {
    try {
      this.chosen = sessionStorage.getItem(PLACE) ?? PROJECT
    } catch {
      this.chosen = PROJECT
    }
    let pending = false
    const projects = () => {
      if (pending) return
      pending = true
      queueMicrotask(() => {
        pending = false
        this.refreshProjects().catch(report)
      })
    }
    const all = async () => {
      await Promise.all([
        loadSettings(),
        this.refreshProjects(),
        this.#refreshTasks(),
        callApp('app/info').then((info) => {
          this.version = info.version
          this.crashLogs = info.crashLogs
        }),
      ])
    }
    const stops = [
      onAnyEvent((event) => {
        switch (event.kind) {
          case 'projects-changed':
            this.#setOpen(event.open, event.selected)
            projects()
            break
          case 'files-changed':
            this.unsaved.set(event.project, event.unsaved)
            break
          case 'settings-changed':
            loadSettings().catch(report)
            break
          case 'task':
            this.#task(event)
            break
          case 'navigate':
            this.#navigate(event)
            break
          case 'view-changed':
            this.docks.get(this.#key(event.editor, event.project))?.viewChanged(event.view, event.change)
            break
        }
      }),
      onMissedEvents(() => void all().catch(report)),
    ]
    // One that fails must not keep the others from being there
    await all().catch(report)
    return () => stops.forEach((stop) => stop())
  }
}

export const shell = new Shell()

export const activateEditor = (editor: string) => shell.activate(editor)

/** The one that shortcuts and menus are about. */
export function activeContext(): Context | undefined {
  const { dock } = shell
  return dock?.ready ? dock.context : undefined
}

/** Shows a panel, in the editor's active view unless a view is given. False when the shown project has no such editor. */
export function openPanel(id: string, options: { view?: number; focus?: boolean } = {}): boolean {
  const editor = editorOfPanel(id)
  if (!shell.activate(editor)) return false
  const dock = shell.needDock(editor)
  const slot = dock?.views.find((view) => view.view === options.view)?.slot
  dock?.show(id, slot, options.focus)
  return true
}

/** The page that the Tools panel of an editor shows. */
export const openTools = new SvelteMap<string, string>()

/**
 * Shows a tool. False when there is none with this id, or the shown project has said that it doesn't have it. It is asked when
 * the editor is shown for the first time: before that this is true, and if the answer is no, the first tool is there.
 */
export function openTool(link: string): boolean {
  const id = toolId(link)
  if (!id) return false
  const editor = editorOfPanel(id)
  if (shell.selected !== null && shell.hasTool.get(shell.selected)?.get(id) === false) return false
  openTools.set(editor, id)
  return openPanel(toolsPanel(shell.pagesOf(editor, shell.selected)))
}

/** Follows a link: `param/select/new/NpcParam/100`. */
export async function navigate(command: string, project = shell.selected) {
  if (project === null) return
  finishEdits()
  await projectApi(project).call('project/navigate', command)
}

/** Files that couldn't be saved, for the dialog. */
export const unsaved = $state<{ failed: SaveReport['failed']; error?: unknown }>({ failed: [] })

/** What asks the user about the held files of a project. False: it can't show them. */
const askers = new Map<ProjectId, () => Promise<boolean>>()

/** Files that failed as `Held` are left out of the dialog about a save while something asks about them. Gives what ends it. */
export function asksAboutHeld(project: ProjectId, ask: () => Promise<boolean>) {
  askers.set(project, ask)
  return () => void (askers.get(project) === ask && askers.delete(project))
}

/** Asks what an editor asks before a save. The failure of a question doesn't keep the user from saving. */
async function maySave(api: ProjectApi, editor: string, view: number | null, isClosing = false): Promise<boolean> {
  try {
    return (await saveChecks.get(editor)?.(api, view, isClosing)) ?? true
  } catch (error) {
    report(error)
    return true
  }
}

/** For everything unsaved in a project. */
export async function mayAllBeSaved(api: ProjectApi, isClosing = false): Promise<boolean> {
  if (!saveChecks.size) return true
  const editors = new Set((await api.call('files/unsaved')).files.map(({ editor }) => editor))
  for (const editor of editors) if (!(await maySave(api, editor, null, isClosing))) return false
  return true
}

async function save(project: ProjectId, may: () => Promise<boolean>, run: () => Promise<SaveReport>) {
  // What is being typed belongs to the file
  finishEdits()
  try {
    if (!(await may())) return
    // Its warnings are in the log
    const { failed } = await run()
    const others = failed.filter(({ error }) => error.code !== 'Held')
    const asked =
      others.length < failed.length &&
      (await askers
        .get(project)?.()
        .catch(() => false))
    unsaved.failed = asked ? others : failed
  } catch (error) {
    if ((error as ApiError).code !== 'Cancelled') unsaved.error = error
  }
}

/** What the active view of the shown editor has. */
export async function saveCurrent() {
  const context = activeContext()
  if (!context?.api) return
  const { api, editor, view } = context
  await save(
    api.id,
    () => maySave(api, editor, view),
    () => api.startTask('files/save', { editor, scope: { kind: 'Current', view } }).done,
  )
}

/** For a save of its own that an editor starts when the user has decided: what fails is told as after any other. */
export const saveWith = (project: ProjectId, run: () => Promise<SaveReport>) => save(project, async () => true, run)

/** Everything unsaved in the shown project. */
export async function saveAll() {
  if (shell.selected === null) return
  const api = projectApi(shell.selected)
  await save(
    api.id,
    () => mayAllBeSaved(api),
    () => api.startTask('files/save-all').done,
  )
}

export async function undo() {
  const context = activeContext()
  if (context?.api) await context.api.call('edit/undo', context.history)
}

export async function redo() {
  const context = activeContext()
  if (context?.api) await context.api.call('edit/redo', context.history)
}
