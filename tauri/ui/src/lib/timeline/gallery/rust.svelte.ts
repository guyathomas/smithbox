/** What Rust does for the three editors of this page: it keeps the data, the selection and the clock, and answers a little later. */
import { ApiError } from '$lib/api'
import type { ItemId, Picked, Span } from '..'

const ANSWER = 30

const answer = <T>(work: () => T) =>
  new Promise<T>((resolve, reject) =>
    setTimeout(() => {
      try {
        resolve(work())
      } catch (error) {
        reject(error as Error)
      }
    }, ANSWER),
  )

export const refusal = (message: string) => new ApiError({ code: 'Invalid', message, details: null })

/** A document with an undo history. `live` shows an edit that isn't done yet: the next one, an edit or `cancel` takes it back. */
export function documentOf<T>(first: T) {
  let saved = first
  let shown = $state.raw(first)
  const history: T[] = []
  return {
    get now() {
      return shown
    },
    live: (change: (data: T) => T) => answer(() => (shown = change(saved))),
    edit: (change: (data: T) => T) =>
      answer(() => {
        try {
          const next = change(saved)
          // Such as a scale that rounds to the same frames: that is no step to undo
          if (JSON.stringify(next) !== JSON.stringify(saved)) history.push(saved)
          saved = next
        } finally {
          shown = saved
        }
      }),
    cancel: () => answer(() => (shown = saved)),
    undo: () => answer(() => (shown = saved = history.pop() ?? saved)),
  }
}

/** What can be picked: which ids it stands for, and where it is. */
export interface Pickable {
  id: ItemId
  ids?: readonly number[]
  row: number
  start: number
  end: number
}

export function selectionOf() {
  let ids = $state.raw<readonly number[]>([])
  const resolve = (pick: Picked, items: readonly Pickable[]): readonly number[] => {
    const idsOf = (some: readonly Pickable[]) => [...new Set(some.flatMap(({ id, ids }) => ids ?? [id as number]))]
    if (pick.kind === 'none') return []
    if (pick.kind === 'box') {
      const { rows, span, add } = pick
      const inside = ({ row, start, end }: Pickable) =>
        row >= rows[0] &&
        row <= rows[1] &&
        (start === end ? start >= span.start : end > span.start) &&
        start <= span.end
      return [...new Set([...(add ? ids : []), ...idsOf(items.filter(inside))])]
    }
    const own = idsOf(items.filter(({ id }) => id === pick.id))
    if (pick.kind === 'only') return own
    const rest = ids.filter((id) => !own.includes(id))
    return pick.kind === 'toggle' && own.every((id) => ids.includes(id)) ? rest : [...rest, ...own]
  }
  return {
    /** In the order they were picked: the first is the one that the properties show. */
    get ids() {
      return ids
    },
    pick: (pick: Picked, items: () => readonly Pickable[]) => answer(() => (ids = resolve(pick, items()))),
    set: (next: readonly number[]) => answer(() => (ids = next)),
  }
}

export function playerOf(range: () => Span, fps = 30) {
  let at = $state(0)
  let playing = $state(false)
  let last = 0
  const run = (now: number) => {
    if (!playing) return
    at += ((now - last) / 1000) * fps
    last = now
    const { start, end } = range()
    if (at > end) at = start
    requestAnimationFrame(run)
  }
  const seek = (to: number) =>
    answer(() => {
      playing = false
      at = Math.min(Math.max(to, range().start), range().end)
    })
  return {
    get at() {
      return at
    },
    get playing() {
      return playing
    },
    /** Pauses, as in the C# program. */
    seek,
    step: (by: number) => seek(Math.round(at) + by),
    toggle() {
      playing = !playing
      last = performance.now()
      if (playing) requestAnimationFrame(run)
    },
  }
}
