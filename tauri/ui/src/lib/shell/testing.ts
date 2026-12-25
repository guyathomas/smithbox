/** For tests of the shell and of editors in it: what core-app-host does, in the page. */
import type { Event, LogLine, OpenProjectInfo, ProjectId, SaveScope, TaskInfo, UnsavedFile } from '$lib/api'
import { ApiError } from '$lib/api'
import { mockBackend, type Mock, type MockHandlers } from '$lib/api/mock'
import type { EditorState, ListedProject } from '../../bindings/sb-core/app_host'
import type { BindingInfo, KeybindId, KeybindInfo } from '../../bindings/sb-settings/settings'
import keybinds from './demo/keybinds.json'

export interface FakeProgram {
  mock: Mock
  open: OpenProjectInfo[]
  selected: ProjectId | null
  /** The state of each editor, by the id of the project. */
  editors: Record<ProjectId, Record<string, EditorState>>
  unsaved: Record<ProjectId, UnsavedFile[]>
  /** Names of files that can't be saved. */
  broken: Set<string>
  /** Names of files that are held back until the user decides. */
  held: Set<string>
  saving: boolean
  /** tauri-layout.json */
  layout: string | null
  settings: Record<string, unknown>
  /** What `files/save` was asked for. */
  saved: { project: ProjectId; editor: string; scope: SaveScope }[]
  exited: boolean
  addProject(name: string, editors?: string[], game?: number): OpenProjectInfo
  setUnsaved(project: ProjectId, files: UnsavedFile[]): void
  log(line: Partial<LogLine> & { text: string }): void
  task(info: Partial<TaskInfo> & { id: number }): void
  changed(): void
}

const defaults = keybinds as unknown as { id: KeybindId; bindings: BindingInfo[] }[]

/** The keys the C# program begins with. */
export const defaultKeys: Partial<Record<KeybindId, BindingInfo[]>> = Object.fromEntries(
  defaults.map(({ id, bindings }) => [id, bindings]),
)

export function fakeProgram(more: MockHandlers = {}): FakeProgram {
  let lines: LogLine[] = []
  let nextProject = 1
  const games = new Map<ProjectId, number>()
  const refuse = (message: string) => new ApiError({ code: 'Refused', message, details: null })

  const need = (project: ProjectId | null) => {
    if (project === null || !program.open.some(({ id }) => id === project)) {
      throw new ApiError({ code: 'NotFound', message: 'The project was closed', details: null })
    }
    return project
  }
  const saveFiles = (project: ProjectId, which: (file: UnsavedFile) => boolean) => {
    const files = program.unsaved[project]!.filter(which)
    const failed = files.filter(({ name }) => program.broken.has(name) || program.held.has(name))
    program.setUnsaved(
      project,
      program.unsaved[project]!.filter((file) => !which(file) || failed.includes(file)),
    )
    return {
      saved: files.filter((file) => !failed.includes(file)).map((file) => file.name),
      failed: failed.map(({ name }) => ({
        name,
        error: program.held.has(name)
          ? { code: 'Held' as const, message: `${name} was not saved, as the game can't load it.`, details: null }
          : { code: 'Io' as const, message: 'Another program has the file open.', details: `Param/${name}` },
      })),
      warnings: [],
    }
  }
  const close = (project: ProjectId, discard = false) => {
    if (!discard && program.unsaved[project]?.length) throw refuse('There are unsaved changes')
    program.open = program.open.filter(({ id }) => id !== project)
    delete program.unsaved[project]
    if (program.selected === project) program.selected = program.open.at(-1)?.id ?? null
    program.changed()
  }

  const program: FakeProgram = {
    mock: undefined as unknown as Mock,
    open: [],
    selected: null,
    editors: {},
    unsaved: {},
    broken: new Set(),
    held: new Set(),
    saving: false,
    layout: null,
    settings: {},
    saved: [],
    exited: false,
    addProject(name, editors = ['param'], game = 0) {
      const id = nextProject++
      const project: OpenProjectInfo = { id, guid: `guid-${name}`, name, state: 'Loaded' }
      program.open = [...program.open, project]
      program.editors[id] = Object.fromEntries(editors.map((editor) => [editor, { kind: 'Loaded' }]))
      program.unsaved[id] = []
      games.set(id, game)
      program.selected = id
      return project
    },
    setUnsaved(project, files) {
      program.unsaved[project] = files
      program.mock.emit({ kind: 'files-changed', project, unsaved: files })
    },
    log(line) {
      const full: LogLine = {
        number: (lines.at(-1)?.number ?? 0) + 1,
        time: '12:34:56',
        level: 'Information',
        priority: 'Normal',
        source: 'Smithbox',
        details: null,
        ...line,
      }
      lines = [...lines, full]
      program.mock?.emit({ kind: 'log', ...full })
    },
    task(info) {
      program.mock.emit({
        kind: 'task',
        project: null,
        command: 'test/task',
        title: '',
        progress: null,
        message: '',
        state: 'Running',
        ...info,
      })
    },
    changed() {
      program.mock.emit({ kind: 'projects-changed', open: program.open, selected: program.selected } as Event)
    },
  }

  program.mock = mockBackend({
    'settings/get': ({ keys }) =>
      Object.fromEntries((keys ?? []).filter((key) => key in program.settings).map((k) => [k, program.settings[k]])),
    'settings/set': ({ values }) => {
      Object.assign(program.settings, values)
      program.mock.emit({ kind: 'settings-changed', keys: Object.keys(values) })
      return null
    },
    'settings/keybinds': () => ({
      keys: defaults.map(({ id, bindings }): KeybindInfo<KeybindId> => ({
        id,
        category: 'Common',
        categoryTitle: '',
        title: id,
        help: '',
        hidden: false,
        bindings,
        defaults: bindings,
      })),
      mouse: [],
    }),
    'settings/theme': () => ({ name: '', colors: {} }),
    'settings/localization': () => ({ language: 'English', texts: {} }),
    'task/list': () => [],
    'project/list': () => ({
      projects: program.open.map(({ id, guid, name, state }): ListedProject => ({
        configuration: {
          guid,
          name,
          projectPath: '',
          dataPath: '',
          folderTag: '',
          enableExternalMaterialData: false,
          editors: [],
        },
        game: games.get(id) ?? 0,
        gameFolder: 'ER',
        autoLoad: false,
        open: id,
        state,
      })),
      open: program.open,
      selected: program.selected,
      loading: null,
    }),
    'project/select': ({ project }) => {
      program.selected = need(project)
      program.changed()
      return null
    },
    'project/close': ({ project, discard }) => {
      close(project, discard)
      return null
    },
    'project/editors': (_, { project }) =>
      Object.entries(program.editors[need(project)]!).map(([id, state]) => ({
        id,
        availability: { kind: 'Available' },
        state,
      })),
    'project/editor-shown': () => null,
    'project/navigate': (command, { project }) => {
      program.mock.emit({ kind: 'navigate', project: need(project), command })
      return null
    },
    'files/unsaved': (_, { project }) => ({ files: program.unsaved[need(project)]!, saving: program.saving }),
    'files/save': ({ editor, scope }, { project }) => {
      program.saved.push({ project: need(project), editor, scope })
      return saveFiles(project!, (file) => file.editor === editor)
    },
    'files/save-all': (_, { project }) => saveFiles(need(project), () => true),
    'edit/steps': () => ({ version: 1, refused: null, undo: [], redo: [] }),
    'edit/undo': () => null,
    'edit/redo': () => null,
    'log/lines': ({ after }) => lines.filter((line) => line.number > (after ?? -1)),
    'app/info': () => ({ version: '3.0.0', crashLogs: '/home/user/Crash Logs', logFile: null }),
    'app/exit': ({ discard }) => {
      if (!discard && Object.values(program.unsaved).some((files) => files.length)) throw refuse('Unsaved changes')
      program.exited = true
      return null
    },
    'page/alive': () => null,
    'page/error': ({ message, stack }) => {
      program.log({ level: 'Error', text: message, details: stack ?? null })
      return '/home/user/Crash Logs/Log 2026-12-23--12-00-00.txt'
    },
    'page/layout': () => program.layout,
    'page/save-layout': (text) => {
      program.layout = text
      return null
    },
    'platform/write-clipboard': () => null,
    'platform/open-link': () => null,
    'platform/open-folder': () => null,
    ...more,
  })
  return program
}
