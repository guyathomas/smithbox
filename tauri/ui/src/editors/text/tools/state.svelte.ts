import { onEvent, type ProjectApi, type ProjectId } from '$lib/api'
import { MergeForm } from '$lib/merge/state.svelte'
import { Job, report } from '$lib/shell'
import type {
  StoredTexts,
  SyncedTexts,
  TextCoverage,
  TextMergeGaps,
  TextReplacement,
  TextSearchQuery,
} from '../../../bindings/ed-text/tools'

/** What the user wrote and chose for one view. It is there as long as the view is, also while no tool shows it. */
export class Forms {
  search = $state<TextSearchQuery>({ term: '', within: 'PrimaryLanguage', by: 'All', ignoreCase: true })
  readonly searching = new Job()

  replacement = $state<TextReplacement>({
    pattern: '',
    with: '',
    within: 'PrimaryLanguage',
    by: 'All',
    ignoreCase: false,
    multiLine: false,
    singleLine: false,
    ignoreSpace: false,
  })
  readonly replacing = new Job()

  /** Undefined: the primary language. */
  syncSource = $state<number>()
  syncTargets = $state<number[]>([])
  synced = $state.raw<SyncedTexts>()
  readonly syncing = new Job()

  coverageSource = $state<number>()
  coverage = $state.raw<TextCoverage[]>()
  /** The language that it was made from. */
  comparedWith = $state<string>()
  readonly covering = new Job()

  readonly merge = new MergeForm()
  /** What the last merge added and other languages lack. */
  gaps = $state.raw<TextMergeGaps>()
  readonly filling = new Job()

  transferTab = $state<'import' | 'export'>('import')
  /** The path of the export that is selected in the list. */
  chosen = $state<string>()
  exportName = $state('')
  /** What is in the last file that was exported. */
  output = $state.raw('')
}

const forms = new Map<string, Forms>()

export function formsOf(project: ProjectId, view: number): Forms {
  watch()
  const key = `${project}/${view}`
  const known = forms.get(key) ?? new Forms()
  forms.set(key, known)
  return known
}

/** The exports of a project that can be imported. Files that others put there are found when it is asked for again. */
class Exports {
  list = $state.raw<StoredTexts[]>([])
  readonly job = new Job()
  readonly #api: ProjectApi

  constructor(api: ProjectApi) {
    this.#api = api
  }

  async refresh() {
    await this.job.run((options) => {
      const task = this.#api.startTask('text/exports', null, options)
      task.done.then(
        (list) => void (this.list = list),
        () => {},
      )
      return task
    })
  }

  /** For a menu, which shows what is known: the answer is there for the next one at the latest. */
  peek(): StoredTexts[] {
    if (!this.job.running) queueMicrotask(() => void this.refresh().catch(report))
    return this.list
  }
}

const exports = new Map<ProjectId, Exports>()

export function exportsOf(api: ProjectApi): Exports {
  watch()
  const known = exports.get(api.id) ?? new Exports(api)
  exports.set(api.id, known)
  return known
}

let isWatched = false

/** The next view can get the number of one that was closed. */
function watch() {
  if (isWatched) return
  isWatched = true
  onEvent('view-changed', ({ project, editor, view, change }) => {
    if (editor === 'text' && change === 'Closed') forms.delete(`${project}/${view}`)
  })
  onEvent('projects-changed', ({ open }) => {
    const isOpen = (project: number) => open.some(({ id }) => id === project)
    for (const key of [...forms.keys()]) if (!isOpen(Number(key.split('/')[0]))) forms.delete(key)
    for (const project of [...exports.keys()]) if (!isOpen(project)) exports.delete(project)
  })
}

export const isSame = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b)
