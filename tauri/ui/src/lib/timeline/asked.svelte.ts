/**
 * What was asked of Rust and isn't in the items yet. Until it is, they are shown as they were asked to be, so that nothing
 * jumps back and forth: a bar stays where it was dropped, and what was pressed can be dragged at once.
 */
import type { Span } from './axis'
import { draggedOf, pickedOf, placeOf, wanted, type Items, type Wanted } from './preview'
import type { Bar, Drag, ItemId, Mark, Picked } from './types'

/** For how long after the answer, in case that the items never change: as in the kit's fields. */
const SETTLE = 300

interface Asked {
  /** Rust has answered. */
  settled: boolean
  /** The items when it was asked. */
  items: Items
}

interface Hold extends Asked {
  drag: Drag
  /**
   * The places that were dragged, and what was there. By place and not only by id, because an id may be made of it: a key
   * that is known by its row and frame is another one after it was moved. Undefined: Rust has moved the items already.
   */
  from?: Map<string, Set<ItemId>>
  /** Where they go. */
  to?: Set<string>
}

const all = ({ bars, marks }: Items): (Bar | Mark)[] => [...bars, ...marks]
const chosen = (items: Items) => all(items).filter(({ selected }) => selected)

export function askedOf(options: { items: () => Items; extent: () => Span }) {
  let picks = $state.raw<readonly (Asked & { pick: Wanted })[]>([])
  let holds = $state.raw<readonly Hold[]>([])

  const shown = $derived.by(() => {
    let items = options.items()
    for (const { pick } of picks) items = pickedOf(items, pick)
    for (const hold of holds) {
      const { drag, from } = hold
      if (!from || isThere(hold, items)) continue
      items = draggedOf(items, drag, options.extent(), (item) => {
        const were = from.get(placeOf(item))
        return !!were && (were.has(item.id) || !!item.selected)
      })
    }
    return items
  })

  /** The items are those after the edit: they have left where they were, or are where they should go. */
  function isThere({ from, to }: Hold, items: Items): boolean {
    if (!from || !to) return true
    const now = new Set(all(items).map(placeOf))
    return [...from.keys()].some((place) => !now.has(place)) || [...to].every((place) => now.has(place))
  }

  function hasCome(one: Asked): boolean {
    const now = options.items()
    if (now.bars === one.items.bars && now.marks === one.items.marks) return false
    // Newer items that are where they were may be the answer to an older question
    const hold = holds.find((hold) => hold === one)
    return !hold || isThere(hold, now)
  }

  function route(drag: Drag): Pick<Hold, 'from' | 'to'> {
    const from = new Map<string, Set<ItemId>>()
    for (const item of chosen(shown)) {
      const place = placeOf(item)
      from.set(place, (from.get(place) ?? new Set()).add(item.id))
    }
    const after = draggedOf(shown, drag, options.extent(), (item) => !!item.selected)
    return { from, to: new Set(chosen(after).map(placeOf)) }
  }

  function remove(one: Asked) {
    if (picks.some((other) => other === one)) picks = picks.filter((other) => other !== one)
    if (holds.some((other) => other === one)) holds = holds.filter((other) => other !== one)
  }

  /** Follows the answer. A refusal takes it back at once, and goes on to the window's `unhandledrejection`. */
  function wait(one: Asked, result: unknown) {
    const settled = () => {
      one.settled = true
      if (hasCome(one)) remove(one)
      else setTimeout(() => remove(one), SETTLE)
    }
    if (!(result instanceof Promise)) return settled()
    result.then(settled, (error: unknown) => {
      remove(one)
      throw error
    })
  }

  // Not before the rest of the component: `items` depends on `holding`
  $effect(() => {
    options.items()
    for (const one of [...picks, ...holds]) if (one.settled && hasCome(one)) remove(one)
  })

  return {
    /** The items as they were asked to be. */
    get shown() {
      return shown
    },
    /** Something was dropped, and the items haven't found their new rows yet. */
    get holding() {
      return holds.length > 0
    },
    /** `send` tells Rust. An editor without Rust may have changed the items when it returns. */
    pick(pick: Picked, send: () => unknown) {
      const one = { pick: wanted(pick, shown), settled: false, items: options.items() }
      const result = send()
      picks = [...picks, one]
      wait(one, result)
    },
    /** `live`: Rust has moved the items during the drag. */
    drop(drag: Drag, live: boolean, send: () => unknown) {
      const one: Hold = { drag, ...(live ? {} : route(drag)), settled: false, items: options.items() }
      const result = send()
      holds = [...holds, one]
      wait(one, result)
    },
    /** Something else is shown now. */
    clear() {
      picks = []
      holds = []
    },
  }
}
