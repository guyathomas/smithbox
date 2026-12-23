/** Asks for what is seen and isn't loaded, for editors with too many items to give them all. */
import { untrack } from 'svelte'
import type { TimelineWindow } from './types'

interface Question {
  about: string
  /** What was seen then. */
  seen: TimelineWindow
  asked: TimelineWindow
  failed: boolean
}

export interface LoadingOptions {
  /** What the items belong to. */
  about: () => string
  /** Undefined: it isn't known yet. */
  seen: () => TimelineWindow | undefined
  /** How many rows there are. */
  rows: () => number
  load: () => ((window: TimelineWindow) => unknown) | undefined
}

export function loadSeen(options: LoadingOptions) {
  let last: Question | undefined
  /** Rust hasn't answered it. */
  let open = $state.raw<Question>()

  $effect(() => {
    const [load, seen, about] = [options.load(), options.seen(), options.about()]
    // One question at a time, but nothing waits for what belongs to something else
    if (!load || !seen || open?.about === about) return
    // What has failed is asked for again when the view changes. At once it would never stop
    if (last?.about === about && (last.failed ? last.seen === seen : covers(last.asked, seen))) return
    const question: Question = { about, seen, asked: around(seen, options.rows()), failed: false }
    last = question
    const result = untrack(() => load(question.asked))
    if (!(result instanceof Promise)) return
    open = question
    const close = () => {
      if (open === question) open = undefined
    }
    result.then(close, (error: unknown) => {
      question.failed = true
      close()
      // On to the window's `unhandledrejection`
      throw error
    })
  })
}

const covers = (loaded: TimelineWindow, seen: TimelineWindow): boolean =>
  seen.firstRow >= loaded.firstRow &&
  seen.lastRow <= loaded.lastRow &&
  seen.from >= loaded.from &&
  seen.to <= loaded.to &&
  // Closer than this, what was joined can be told apart
  seen.perPixel * 2 > loaded.perPixel

/** Half as much on each side. */
function around({ firstRow, lastRow, from, to, perPixel }: TimelineWindow, rows: number): TimelineWindow {
  const more = Math.ceil((lastRow - firstRow) / 2)
  const wide = to - from
  return {
    firstRow: Math.max(firstRow - more, 0),
    lastRow: Math.min(lastRow + more, rows),
    from: from - wide / 2,
    to: from + wide * 1.5,
    perPixel,
  }
}
