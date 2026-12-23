/**
 * What the tools of this package keep for a project, such as what was typed. Their pages go away whenever another tool or
 * tab is shown, while a search or a report goes on.
 */
import { SvelteMap } from 'svelte/reactivity'
import {
  ApiError,
  onAnyEvent,
  onEvent,
  onMissedEvents,
  type ProjectApi,
  type ProjectId,
  type Task,
  type TaskInfo,
  type TaskOptions,
} from '$lib/api'
import { latest } from '$lib/kit'
import { report } from '$lib/shell'
import type { CompareProjects } from '../../../bindings/ed-param/finders_compare'
import { finders, newForm, type Form } from './finders'

/** One for each open project, made when it is first asked for. */
export function perProject<T>(make: (api: ProjectApi) => T): (api: ProjectApi) => T {
  const all = new Map<ProjectId, T>()
  let isWatching = false
  return (api) => {
    const known = all.get(api.id)
    if (known) return known
    const made = make(api)
    all.set(api.id, made)
    if (!isWatching) {
      isWatching = true
      onEvent('projects-changed', ({ open }) => {
        for (const id of all.keys()) if (!open.some((project) => project.id === id)) all.delete(id)
      })
    }
    return made
  }
}

/** A task that a new one takes the place of. */
export class Job<R = unknown> {
  running = $state(false)
  info = $state.raw<TaskInfo>()
  error = $state.raw<ApiError>()
  /** Goes up when one ends: what it left in Rust is asked for again. */
  round = $state(0)
  #task: Task<R> | undefined

  /** Why it failed. Undefined also when it was cancelled. */
  async run(start: (options: TaskOptions) => Task<R>): Promise<ApiError | undefined> {
    this.cancel()
    const task: Task<R> = start({ onprogress: (info) => void (this.#task === task && (this.info = info)) })
    this.#task = task
    this.info = this.error = undefined
    this.running = true
    let failure: ApiError | undefined
    try {
      await task.done
    } catch (reason) {
      const error = ApiError.from(reason)
      if (error.code !== 'Cancelled') failure = error
    }
    if (this.#task === task) {
      this.#task = undefined
      this.error = failure
      this.running = false
      this.round++
    }
    return failure
  }

  cancel() {
    this.#task?.cancel().catch(report)
  }
}

export type ComparisonTab = 'Report' | 'Params' | 'Row' | 'Field'

class Kept {
  finder = $state<keyof typeof finders>('FieldNames')
  forms = $state({
    FieldNames: newForm(),
    FieldValues: newForm(),
    RowNames: newForm(),
    RowIds: newForm(),
    ValueSets: newForm(),
    IdSets: newForm(),
  } satisfies Record<keyof typeof finders, Form>)
  readonly searches = {
    FieldNames: new Job(),
    FieldValues: new Job(),
    RowNames: new Job(),
    RowIds: new Job(),
    ValueSets: new Job(),
    IdSets: new Job(),
  } satisfies Record<keyof typeof finders, Job>

  /** The params whose rows the results of the Modified Filter show. */
  opened = $state.raw<number[]>([])

  comparison = $state<ComparisonTab>('Report')
  /** For the report. The guid of a project, or nothing for the game. */
  against = $state('')
  importOwnNames = $state(false)
  importOtherNames = $state(false)
  targets = $state.raw<string[]>([])
  readonly report = new Job()
  /** Those that load other projects, by guid. */
  readonly loading = new SvelteMap<string, Job>()
}

export const keptOf = perProject(() => new Kept())

/** The other projects of the same game. The menu shows them too, so they are kept outside of the pages. */
class Others {
  value = $state.raw<CompareProjects>()
  error = $state.raw<ApiError>()
  readonly refresh: () => void

  constructor(api: ProjectApi) {
    const ask = latest(async () => {
      try {
        this.value = await api.call('param/compare/projects')
        this.error = undefined
      } catch (reason) {
        this.error = ApiError.from(reason)
      }
    })
    this.refresh = () => ask.call()
    const stops = [
      onAnyEvent((event) => {
        if (event.kind === 'projects-changed') {
          if (event.open.some((project) => project.id === api.id)) this.refresh()
          else stops.forEach((stop) => stop())
        } else if (event.kind === 'view-changed' && event.project === api.id && event.change === 'Filter') {
          this.refresh()
        }
      }),
      onMissedEvents(this.refresh),
    ]
    this.refresh()
  }
}

export const othersOf = perProject((api) => new Others(api))

/** Loads the params of another project, or loads them again. Several can be loaded at once. */
export async function loadOther(api: ProjectApi, guid: string): Promise<ApiError | undefined> {
  const { loading } = keptOf(api)
  if (loading.get(guid)?.running) return undefined
  // Those that ended, with the errors they showed
  for (const [other, job] of loading) if (!job.running) loading.delete(other)
  const job = new Job()
  loading.set(guid, job)
  return job.run((options) => api.startTask('param/compare/load', { guid }, options))
}
