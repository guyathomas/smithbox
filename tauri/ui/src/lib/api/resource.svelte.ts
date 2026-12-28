import { untrack } from 'svelte'
import type { Event } from '../../bindings/contract'
import { ApiError } from './error'
import { connected, isConnected, onAnyEvent, onMissedEvents } from './events'
import { getScope } from './scope'

/** What an answer about documents carries. Any other answer is fine too. */
interface Versioned {
  version?: number
  docs?: number[]
}

export interface ResourceOptions<T> {
  /**
   * Whether an event makes the value outdated. Without this it is a `doc-changed` of the component's project for one of
   * the value's `docs`, or for any document if the value names none.
   */
  outdated?: (event: Event, value: T | undefined) => boolean
}

export interface Resource<T> {
  /** The last answer, also while a newer one is on its way. */
  readonly value: T | undefined
  /** Why the last request failed. */
  readonly error: ApiError | undefined
  readonly loading: boolean
  refresh(): void
}

/**
 * A query result that stays up to date: `const rows = resource(() => api.call('param/rows', { view }))`. It asks again
 * when something reactive that the function reads changes, and after events that make the value outdated. Call it while
 * a component is made.
 */
export function resource<T>(ask: () => Promise<T>, options: ResourceOptions<T> = {}): Resource<T> {
  const project = getScope()?.id
  let value = $state.raw<T>()
  let error = $state.raw<ApiError>()
  let loading = $state(false)
  let round = $state(0)

  let request = 0
  let asking = false
  /** An event came while a request was on its way. */
  let again = false
  let newest = 0
  // While the selection changes, value still describes the previous documents.
  // Check changes it didn't recognize against the next answer as well.
  const pending: Extract<Event, { kind: 'doc-changed' }>[] = []

  const refresh = () => untrack(() => round++)
  const outdated = options.outdated ?? changesDocs

  function changesDocs(event: Event, value: T | undefined): boolean {
    if (event.kind !== 'doc-changed' || (project !== undefined && event.project !== project)) return false
    const docs = (value as Versioned | null | undefined)?.docs
    return !docs || event.docs.some((doc) => docs.includes(doc))
  }

  $effect(() => {
    const stop = [
      onAnyEvent((event) => {
        if (!outdated(event, value)) {
          if (asking && event.kind === 'doc-changed' && (project === undefined || event.project === project)) {
            // During long-running loads a stream of edits can outrun the answer.
            // Fall back to one more request instead of keeping an unbounded queue.
            if (pending.length < 256) pending.push(event)
            else again = true
          }
          return
        }
        if (event.kind === 'doc-changed') newest = Math.max(newest, event.version)
        // One request at a time, however fast the events come
        if (asking) again = true
        else refresh()
      }),
      onMissedEvents(refresh),
    ]
    return () => stop.forEach((off) => off())
  })

  $effect(() => {
    void round
    const mine = ++request
    asking = loading = true
    again = false
    newest = 0
    pending.length = 0
    // A change before the connection was there came without an event
    if (!isConnected()) connected().then(refresh, () => {})
    ask().then(
      (answer) => {
        if (mine !== request) return
        for (const event of pending) {
          if (outdated(event, answer)) {
            again = true
            newest = Math.max(newest, event.version)
          }
        }
        const version = (answer as Versioned | null | undefined)?.version
        // Older than an event that has arrived: the next answer is on its way
        if (again && version !== undefined && version < newest) return next()
        value = answer
        error = undefined
        next()
      },
      (reason: unknown) => {
        if (mine !== request) return
        error = ApiError.from(reason)
        next()
      },
    )
    return () => {
      request++
    }
  })

  function next() {
    pending.length = 0
    asking = loading = false
    if (again) refresh()
  }

  return {
    get value() {
      return value
    },
    get error() {
      return error
    },
    get loading() {
      return loading
    },
    refresh,
  }
}
