/** What the pages, dialogs and menus of this package share. */
import { SvelteMap, SvelteSet } from 'svelte/reactivity'
import {
  ApiError,
  onEvent,
  type ProjectApi,
  type ProjectId,
  type Task,
  type TaskInfo,
  type TaskOptions,
} from '$lib/api'
import type {
  CsvInto,
  CsvRows,
  CsvSource,
  CsvText,
  FieldChoice,
  TransferReport,
} from '../../../bindings/ed-param/data_transfer'
import type { GeneratedNames, RowNameOptions } from '../../../bindings/ed-tools/row_names'

/**
 * The most bytes of CSV in a text area. With as much a letter takes a thirtieth of a second to appear and with twice as
 * much a tenth.
 */
export const SHOWN_BYTES = 2 << 20

export function sizeText(bytes: number): string {
  return bytes < 1 << 20 ? `${Math.ceil(bytes / 1024)} KB` : `${(bytes / (1 << 20)).toFixed(1)} MB`
}

/** For what the page can tell by itself. */
export const refusal = (message: string) => new ApiError({ code: 'Invalid', message, details: null })

/** A task that a page started, and what came of it. It belongs to no component, so it goes on without its page. */
export class Job<T> {
  running = $state(false)
  at = $state.raw<TaskInfo>()
  result = $state.raw<T>()
  error = $state.raw<ApiError>()
  #task: Task<T> | undefined

  /** Undefined when it failed. The last one counts: one that still runs is cancelled. */
  async run(start: (options: TaskOptions) => Task<T>): Promise<T | undefined> {
    this.cancel()
    this.running = true
    this.at = this.result = this.error = undefined
    const task = start({ onprogress: (info) => this.#task === task && (this.at = info) })
    this.#task = task
    try {
      const result = await task.done
      if (this.#task !== task) return undefined
      return (this.result = result)
    } catch (reason) {
      const error = ApiError.from(reason)
      if (this.#task === task && error.code !== 'Cancelled') this.error = error
      return undefined
    } finally {
      if (this.#task === task) {
        this.#task = undefined
        this.running = false
      }
    }
  }

  /** Shows why it isn't started. */
  refuse(message: string) {
    this.result = undefined
    this.error = refusal(message)
  }

  cancel() {
    // What there is to say about it, its own end says
    this.#task?.cancel().catch(() => {})
  }
}

/** The name of a row, where the commands take a field. */
export const NAME = 'Name'

export type LineOptions = Omit<Extract<CsvInto, { kind: 'One' }>, 'kind' | 'field'>

/** Every line has to be right, and each one counts. */
export const allLines: LineOptions = {
  ignoreMissingRows: false,
  onlyEmptyNames: false,
  onlyVanillaNames: false,
  skipInvalidLines: false,
}

/** Without a field the CSV has a header that names its fields. */
export const intoOf = (field: string | undefined, options: LineOptions): CsvInto =>
  field === undefined ? { kind: 'All' } : { kind: 'One', field, ...$state.snapshot(options) }

export type Into = 'All' | 'Name' | 'Field'
export type RowKind = CsvRows['kind']
export type Exported = 'AllParams' | 'ModifiedParams' | RowKind

/** An export that is shown. */
export class Output extends Job<CsvText> {
  /** Of the param. */
  name = $state('')

  make(api: ProjectApi, name: string, source: CsvSource) {
    this.name = name
    return this.run((options) => api.startTask('param/csv/text', { source, limit: SHOWN_BYTES }, options))
  }
}

class CsvDraft {
  tab = $state('import')

  /** The CSV that was typed or pasted. The import dialogs have the same one. */
  text = $state.raw('')
  fromFolder = $state(false)
  importFolder = $state('')
  into = $state<Into>('All')
  field = $state('')
  lines = $state<LineOptions>({ ...allLines })
  readonly import = new Job<TransferReport>()

  toFile = $state(false)
  exported = $state<Exported>('All')
  readonly leftOut = new SvelteSet<string>()
  /** The param that `leftOut` is for. */
  leftOutOf = ''
  showFields = $state(true)
  exportFolder = $state('')
  /** What the user called the file for a param, so that another one isn't written over it. */
  readonly files = new SvelteMap<string, string>()
  readonly output = new Output()
  readonly export = new Job<TransferReport>()
}

class NamesDraft {
  answering = $state(false)
  tab = $state('import')
  language = $state('')
  readonly import = new Job<TransferReport>()
  readonly export = new Job<TransferReport>()

  edit = $state('adjust')
  text = $state('')
  at = $state('0')
  texts = $state([''])
  by = $state('')
  target = $state('')
  prefix = $state(' ')
  append = $state(true)

  /** What names are generated from, also by the menus. */
  generated = $state<RowNameOptions>({
    paramRules: true,
    rowText: true,
    animations: true,
    incoming: true,
    textRefs: true,
    paramRefs: true,
    aliases: true,
    onlyUnnamed: true,
    chain: true,
    preferIncoming: true,
    sourceLabel: false,
    animationId: false,
    itemLotMap: false,
  })
  readonly generate = new Job<GeneratedNames>()
}

/** Prefer the field chosen from the field menu or a previous edit if it is available here. */
export function targetOf({ target }: NamesDraft, fields: FieldChoice[]): string {
  return (fields.find(({ path }) => path === target) ?? fields[0])?.path ?? ''
}

export function setNameTarget(project: ProjectId, path: string) {
  const names = draftOf(project).names
  names.target = path
  names.tab = 'edit'
  names.edit = 'inherit'
}

const drafts = new Map<ProjectId, { csv: CsvDraft; names: NamesDraft }>()
let listening: (() => void) | undefined
function follow() {
  listening ??= onEvent('projects-changed', ({ open }) => {
    for (const project of drafts.keys()) if (!open.some(({ id }) => id === project)) drafts.delete(project)
  })
}

export type { CsvDraft, NamesDraft }

/** What the user entered for a project, kept while it is open: another tool or tab takes the page away. */
export function draftOf(project: ProjectId) {
  follow()
  let draft = drafts.get(project)
  if (!draft) drafts.set(project, (draft = { csv: new CsvDraft(), names: new NamesDraft() }))
  return draft
}
