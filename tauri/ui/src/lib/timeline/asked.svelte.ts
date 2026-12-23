/**
 * What was asked of Rust and isn't in the items yet. Until it is, they are shown as they were asked to be, so that nothing
 * jumps back and forth: a bar stays where it was dropped, and what was pressed can be dragged at once.
 */
import { untrack } from 'svelte'
import type { Span } from './axis'
import { allOf, draggedOf, isPicked, pickedOf, placeOf, wanted, type Items } from './preview'
import type { Drag, ItemId, Picked } from './types'

/** For how long after the answer, in case that the items never show it: as in the kit's fields. */
const SETTLE = 300

interface Ask {
  /** The items as they were asked to be. */
  show: (items: Items) => Items
  /** Whether these items are those after it. */
  isIn: (items: Items) => boolean
  /** The rows wait for it as well. */
  holds: boolean
}

interface Asked extends Ask {
  /** The items when it was asked. */
  before: Items
  answered: boolean
  /** Answered long enough ago. */
  late: boolean
}

export interface AskedOptions {
  items: () => Items
  extent: () => Span
  /** Something is held. */
  busy: () => boolean
}

export function askedOf({ items, extent, busy }: AskedOptions) {
  /** In the order in which it was asked. */
  let asks = $state.raw<readonly Asked[]>([])

  /** Newer items may still be the answer to an older question. */
  const hasCome = ({ before, isIn }: Asked, now: Items) =>
    (now.bars !== before.bars || now.marks !== before.marks) && isIn(now)

  /**
   * What these items don't have yet. Rust does them in order, so the items that have one have all before it too, also when no
   * items have come for those.
   */
  const open = (now: Items) => asks.slice(asks.findLastIndex((ask) => ask.answered && hasCome(ask, now)) + 1)

  const shown = $derived(open(items()).reduce((now, ask) => ask.show(now), items()))

  function tidy() {
    const now = items()
    // Given up all at once: the items that come for the last one have the others too. And not while something is held,
    // which would jump away under the pointer
    const givenUp = !busy() && asks.every(({ late }) => late)
    const left = givenUp ? [] : open(now)
    if (left.length < asks.length) asks = left
  }
  // Not before the rest of the component: `items` depends on `holding`
  $effect(() => {
    void [items(), busy()]
    untrack(tidy)
  })

  /** `send` tells Rust. An editor without Rust may have changed the items when it returns. */
  function ask(what: Ask, send: () => unknown) {
    const one: Asked = { ...what, before: items(), answered: false, late: false }
    const result = send()
    asks = [...asks, one]
    const answered = () => {
      one.answered = true
      tidy()
      setTimeout(() => {
        one.late = true
        tidy()
      }, SETTLE)
    }
    if (!(result instanceof Promise)) return answered()
    // A refusal takes it back at once, and goes on to the window's `unhandledrejection`
    result.then(answered, (error: unknown) => {
      asks = asks.filter((other) => other !== one)
      throw error
    })
  }

  const chosen = (items: Items) => allOf(items).filter(({ selected }) => selected)

  return {
    get shown() {
      return shown
    },
    /** Something was dropped or taken back, and the items haven't found their new rows yet. */
    get holding() {
      return asks.some(({ holds }) => holds)
    },
    pick(pick: Picked, send: () => unknown) {
      const now = wanted(pick, shown)
      // The rows of a box are those that are shown, so they have to stay until it has come
      const holds = pick.kind === 'box'
      ask({ show: (items) => pickedOf(items, now), isIn: (items) => isPicked(items, now), holds }, send)
    },
    drop(drag: Drag, send: () => unknown) {
      // By place and not only by id, because an id may be made of it: a key that is known by its row and frame is another
      // one after it was moved
      const from = new Map<string, Set<ItemId>>()
      for (const item of chosen(shown)) {
        const place = placeOf(item)
        from.set(place, (from.get(place) ?? new Set()).add(item.id))
      }
      const to = new Set(chosen(draggedOf(shown, drag, extent(), (item) => !!item.selected)).map(placeOf))
      /** They have left where they were, or are where they should go. Others may have been there all the time. */
      const isIn = (items: Items) => {
        const taken = new Set(allOf(items).map(placeOf))
        const there = new Set(chosen(items).map(placeOf))
        return [...from.keys()].some((place) => !taken.has(place)) || [...to].every((place) => there.has(place))
      }
      const show = (items: Items) =>
        isIn(items)
          ? items
          : draggedOf(items, drag, extent(), (item) => {
              const were = from.get(placeOf(item))
              return !!were && (were.has(item.id) || !!item.selected)
            })
      ask({ show, isIn, holds: true }, send)
    },
    /** Rust has moved the items already, or takes them back. Only the rows wait. */
    rest(send: () => unknown) {
      ask({ show: (items) => items, isIn: () => true, holds: true }, send)
    },
    /** Something else is shown now. */
    clear() {
      asks = []
    },
  }
}
