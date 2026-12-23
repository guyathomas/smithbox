/** The page's half of a list in Rust: `list/*` (sb-contract/src/list.rs). It has the rows around those on screen. */
import {
  ApiError,
  connected,
  onAnyEvent,
  onMissedEvents,
  type DocChanged,
  type Event,
  type HistoryId,
  type ListInfo,
  type ListRow,
  type ProjectApi,
} from '$lib/api'
import type { SelectMode, SelectRows } from '../../bindings/sb-contract/list'

/** What an event makes outdated: the order and number of the rows, or only what they show. */
export type Outdated = 'list' | 'rows'

export interface ListOptions {
  api: ProjectApi
  source: () => string
  args: () => unknown
  /** The view the list belongs to. Without it `view-changed` of every view counts. */
  view: () => HistoryId | undefined
  /** Instead of the rule below. */
  outdated: () => ((event: Event, docs: number[]) => Outdated | undefined) | undefined
  /** The list was made anew; `args`: because it was asked for something else. */
  onrebuilt: (because: 'args' | 'change') => void
}

/** Steps to a row that isn't loaded yet, and selections that wait for an earlier one: those of every list on the page. */
const steps = new Set<Promise<unknown>>()
const flushes = new Set<() => void>()
/** What `afterSelecting` holds back, each until it is on its way. */
const held = new Set<Promise<void>>()

/**
 * Runs `act`, which is for the selected rows, after everything the user has selected up to now. Without this a key such as
 * Delete, pressed right after an arrow key, is for the row before.
 */
export async function afterSelecting<T>(act: () => Promise<T>): Promise<T> {
  let sent = () => {}
  if (steps.size) {
    const mine = new Promise<void>((resolve) => (sent = resolve))
    held.add(mine)
    await Promise.allSettled([...steps])
    held.delete(mine)
  }
  try {
    flushes.forEach((flush) => flush())
    return act()
  } finally {
    sent()
  }
}

/** What is for the rows that are selected now and still waits: a later key must not select others before it is sent. */
export const heldBack = (): Promise<unknown> | undefined => (held.size ? Promise.all(held) : undefined)

export function listOf({ api, source, args, view, outdated, onrebuilt }: ListOptions) {
  let count = $state(0)
  let loaded = $state.raw<{ first: number; rows: ListRow[] }>({ first: 0, rows: [] })
  let error = $state.raw<ApiError>()
  let ready = $state(false)

  let info: ListInfo | undefined
  let range = { first: 0, last: 0 }
  let ended = false
  let pumping = false
  let pumped = Promise.resolve()
  let building = false
  let rebuild = false
  let because: 'args' | 'change' = 'change'
  let rowsStale = false
  let sourceStale = false
  /** How often the rows of this very range were asked for and didn't come. */
  let tries = 0
  /** Changes that came while the list was being made, when it wasn't known yet which documents it is made from. */
  let early: DocChanged[] | undefined

  function classify(event: Event): Outdated | undefined {
    const docs = info?.docs ?? []
    const own = outdated()
    if (own) return own(event, docs)
    if (event.kind === 'doc-changed' && event.project === api.id) {
      if (!event.docs.some((doc) => docs.includes(doc))) return undefined
      // A drag changes a value many times a second. The order follows when it ends
      return event.cause.kind === 'Live' ? 'rows' : 'list'
    }
    if (event.kind === 'view-changed' && event.project === api.id) {
      const mine = view()
      if (mine && (mine.editor !== event.editor || mine.view !== event.view)) return undefined
      return event.change === 'Filter' ? 'list' : 'rows'
    }
    return undefined
  }

  function see(event: Event) {
    if (event.kind === 'doc-changed' && event.project === api.id) early?.push(event)
    const what = classify(event)
    if (what === 'list') {
      rebuild = true
      // The filter is kept in Rust: other rows were asked for, only not with `args`
      if (event.kind === 'view-changed') because = 'args'
    } else if (what === 'rows') rowsStale = true
    else return
    pump()
  }

  const stops = [
    onAnyEvent(see),
    onMissedEvents(() => {
      rebuild = true
      pump()
    }),
  ]

  const covered = () => {
    const last = Math.min(range.last, count)
    return range.first >= last || (range.first >= loaded.first && last <= loaded.first + loaded.rows.length)
  }

  /** One request after another, until there is nothing left to ask. So no answer can overtake a newer one. */
  function pump() {
    if (!pumping && !ended) pumped = work()
  }

  async function work() {
    pumping = true
    let retried = false
    tries = 0
    while (!ended) {
      try {
        if (sourceStale) {
          sourceStale = false
          close()
        }
        if (!info || rebuild) {
          const why = info ? because : 'args'
          building = true
          rebuild = false
          because = 'change'
          early = []
          if (!info) await connected()
          const now = info
            ? await api.call('list/refresh', { list: info.list, args: args() })
            : await api.call('list/open', { source: source(), args: args() })
          info = now
          const missed: DocChanged[] = early
          early = undefined
          if (missed.some((event) => event.version > now.version && event.docs.some((doc) => now.docs.includes(doc)))) {
            rebuild = true
          }
          await fill()
          building = false
          if (!ended && !sourceStale) onrebuilt(why)
        } else if (rowsStale || (!covered() && tries < 3)) {
          await fill()
          // A source that gives too few rows must not be asked for ever
          tries = covered() ? 0 : tries + 1
        } else break
        error = undefined
      } catch (reason) {
        building = false
        early = undefined
        const problem = ApiError.from(reason)
        // Closed on the other side, as after a restart of the program without a window
        if (problem.code === 'NotFound' && info && !retried) {
          retried = true
          info = undefined
          continue
        }
        error = problem
        rowsStale = false
        break
      }
    }
    pumping = false
    if (ended) close()
  }

  /** Asks for the rows on screen and as many before and after. */
  async function fill() {
    if (!info) return
    rowsStale = false
    const span = Math.max(range.last - range.first, 30)
    const first = Math.max(0, range.first - span)
    const answer = await api.call('list/window', { list: info.list, first, count: span * 3 })
    if (ended || !info || answer.version < info.version) return
    count = answer.count
    loaded = { first: answer.first, rows: answer.rows }
    ready = true
  }

  function close() {
    const old = info
    info = undefined
    // Nothing depends on it, and the project may be closed already
    if (old) api.call('list/close', { list: old.list }).catch(() => {})
  }

  interface Selection {
    rows: SelectRows
    mode: SelectMode
  }
  const queue: Selection[] = []
  /** Sent before their turn. */
  let sent: Promise<void>[] = []
  let selecting = false

  async function send({ rows, mode }: Selection) {
    if (!info) return
    try {
      await api.call('list/select', { list: info.list, rows, mode })
    } catch (reason) {
      // The row went away meanwhile
      if (ApiError.from(reason).code !== 'NotFound') throw reason
    }
  }

  const flush = () => void sent.push(...queue.splice(0).map(send))
  flushes.add(flush)

  return {
    get count() {
      return count
    },
    get error() {
      return error
    },
    /** The first rows are there. */
    get ready() {
      return ready
    },
    /** The rows around those on screen. */
    get loaded() {
      return loaded
    },
    /** Undefined when it isn't loaded. */
    row: (index: number): ListRow | undefined => loaded.rows[index - loaded.first],

    setRange(first: number, last: number) {
      // Answers for where the list was before are no reason to give up on where it is now
      if (first !== range.first || last !== range.last) tries = 0
      range = { first, last }
      pump()
    },
    /** The arguments or the source are different. */
    changed(what: 'args' | 'source') {
      if (what === 'source') sourceStale = true
      rebuild = true
      because = 'args'
      pump()
    },
    retry() {
      error = undefined
      rebuild = true
      pump()
    },

    /** The row at an index, asked for if it isn't loaded. */
    async fetch(index: number): Promise<ListRow | undefined> {
      const here = loaded.rows[index - loaded.first]
      if (here || !info || index < 0) return here
      return (await quiet(api.call('list/window', { list: info.list, first: index, count: 1 })))?.rows[0]
    },
    async fetchMany(first: number, many: number): Promise<ListRow[]> {
      if (!info) return []
      return (await quiet(api.call('list/window', { list: info.list, first, count: many })))?.rows ?? []
    },
    async indexOf(id: number | undefined): Promise<number | null> {
      if (id === undefined) return null
      const here = loaded.rows.findIndex((row) => row.id === id)
      if (here >= 0) return loaded.first + here
      return info ? await quiet(api.call('list/index', { list: info.list, id })) : null
    },
    async find(text: string, from: number): Promise<number | null> {
      return info ? await quiet(api.call('list/find', { list: info.list, text, from })) : null
    },

    /** While other rows were asked for that aren't here yet, a promise of them. */
    get rebuilding(): Promise<void> | undefined {
      return pumping && (rebuild || sourceStale || building) ? pumped : undefined
    },
    /** `afterSelecting` waits for this. */
    step<T>(step: Promise<T>): Promise<T> {
      steps.add(step)
      const over = () => void steps.delete(step)
      step.then(over, over)
      return step
    },

    /** Whether what is loaded still lags behind a selection. */
    get selecting() {
      return selecting
    },
    async select(rows: SelectRows, mode: SelectMode) {
      // It makes those before it pointless, as when an arrow key is held
      if (mode === 'Replace') queue.length = 0
      queue.push({ rows, mode })
      if (selecting) return
      selecting = true
      try {
        for (;;) {
          const next = queue.shift()
          const answer = next ? send(next) : sent.shift()
          if (!answer) break
          await answer
        }
      } finally {
        queue.length = 0
        sent = []
        selecting = false
        rowsStale = true
        pump()
      }
    },

    end() {
      ended = true
      flushes.delete(flush)
      stops.forEach((stop) => stop())
      if (!pumping) close()
    },
  }
}

export type ListOf = ReturnType<typeof listOf>

/** The list was closed meanwhile, with its panel or its project: there is nothing to find in it. */
async function quiet<T>(answer: Promise<T>): Promise<T | null> {
  try {
    return await answer
  } catch (reason) {
    if (ApiError.from(reason).code === 'NotFound') return null
    throw reason
  }
}
