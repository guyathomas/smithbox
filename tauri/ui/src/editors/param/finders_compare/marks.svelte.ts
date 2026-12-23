/**
 * The colours of the Modified Filter and of projects that are loaded for comparison, for the lists of params and rows. All
 * rows on screen are asked for together.
 */
import { ApiError, onAnyEvent, onMissedEvents, useProject, type ProjectApi } from '$lib/api'
import { latest } from '$lib/kit'
import { report } from '$lib/shell'
import type { OthersMark } from '../../../bindings/ed-param/finders_compare'
import { perProject } from './state.svelte'

export interface Mark {
  /** The filter matches it. */
  filter: boolean
  others: OthersMark | null
}

export interface Marks {
  /** Goes up when the rules or the other projects change: a search can be about them. */
  readonly round: number
  of(id: number): Mark | undefined
  /** While something with this id is on screen. Returns what ends it. */
  see(id: number): () => void
}

type Ask = (api: ProjectApi, ids: number[]) => Promise<{ round: number; marks: [id: number, mark: Mark][] }>

/** The rules are read once for each project, by whoever needs them first. */
const rules = perProject((api) => {
  let loading: Promise<unknown> | undefined
  return () => {
    loading ??= api.startTask('param/filter/load').done.catch((error: unknown) => {
      loading = undefined
      throw error
    })
    return loading
  }
})

/** Rows of a param, which may be null. Call it while a component is made. */
export function rowMarks(param: () => number | null): Marks {
  return marks(async (api, rows) => {
    const { round, rows: marks } = await api.call('param/filter/marks', { param: param(), rows, params: [] })
    return { round, marks: marks.map((mark) => [mark.row, mark]) }
  })
}

export function paramMarks(): Marks {
  return marks(async (api, params) => {
    const { round, params: marked } = await api.call('param/filter/marks', { param: null, rows: [], params })
    return { round, marks: marked.map((id) => [id, { filter: true, others: null }]) }
  })
}

function marks(ask: Ask): Marks {
  const api = useProject()
  let found = $state.raw<ReadonlyMap<number, Mark>>(new Map())
  let round = $state(0)
  /** How often each is on screen: a row can be in two lists. */
  const seen = new Map<number, number>()
  let isWaiting = false
  let hasFailed = false
  let isGone = false

  const request = latest(async () => {
    if (isGone) return
    try {
      await rules(api)()
      const answer = await ask(api, [...seen.keys()])
      found = new Map(answer.marks)
      round = answer.round
      hasFailed = false
    } catch (error) {
      // Not again for every row that is scrolled into sight
      if (!hasFailed && !isGone && ApiError.from(error).code !== 'NotFound') report(error)
      hasFailed = true
    }
  })
  /** After all rows of this moment have come and gone. */
  function refresh() {
    if (isWaiting) return
    isWaiting = true
    queueMicrotask(() => {
      isWaiting = false
      request.call()
    })
  }

  $effect(() => {
    const stops = [
      onAnyEvent((event) => {
        if (!('project' in event) || event.project !== api.id) return
        // The rules of one param can look at another
        if (event.kind === 'doc-changed' || (event.kind === 'view-changed' && event.change === 'Filter')) refresh()
      }),
      onMissedEvents(refresh),
    ]
    return () => {
      isGone = true
      stops.forEach((stop) => stop())
    }
  })

  return {
    get round() {
      return round
    },
    of: (id) => found.get(id),
    see(id) {
      const count = seen.get(id) ?? 0
      seen.set(id, count + 1)
      if (!count) refresh()
      return () => {
        const rest = (seen.get(id) ?? 1) - 1
        if (rest) seen.set(id, rest)
        else seen.delete(id)
      }
    },
  }
}
