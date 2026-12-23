/**
 * During a drag the rows stay as they were when it began, or a bar would jump to another lane under the pointer whenever it
 * meets a neighbour. The items may come anew from Rust meanwhile and keep their rows by their ids.
 */
import type { Span } from './axis'
import type { Items } from './preview'
import type { Bar, ItemId, Mark, Row } from './types'

export interface Frozen {
  rows: readonly Row[]
  items: Items
  extent: Span
  /** The row of each item. Made when it is needed first. */
  places?: Map<ItemId, number>
}

export function intoFrozen(frozen: Frozen, items: Items, rows: readonly Row[]): Items {
  const { bars, marks } = frozen.items
  if (items.bars === bars && items.marks === marks) return items
  const places = (frozen.places ??= new Map([...bars, ...marks].map((item) => [item.id, item.row])))
  const byId = new Map(frozen.rows.map((row, index) => [row.id, index]))
  // One that is new, because the view has moved, goes to the row it is in now. If there is none, it is shown after the drag
  const place = <T extends Bar | Mark>(item: T): T[] => {
    const row = places.get(item.id) ?? byId.get(rows[item.row]?.id ?? '')
    if (row === undefined) return []
    return row === item.row ? [item] : [{ ...item, row }]
  }
  return { bars: items.bars.flatMap(place), marks: items.marks.flatMap(place) }
}

/**
 * Where rows that are shown are now, from the first to the last. Undefined: none of them is left. Only those that were there,
 * so that what is told is what was seen.
 */
export function rowsNow(shown: readonly Row[], now: readonly Row[], [first, last]: readonly [number, number]) {
  const places = new Map(now.map(({ id }, index) => [id, index]))
  const found = shown.slice(first, last + 1).flatMap(({ id }) => places.get(id) ?? [])
  return found.length ? ([Math.min(...found), Math.max(...found)] as [number, number]) : undefined
}

/** What there is may grow during a drag, but not shrink. */
export const joined = (a: Span, b: Span): Span => ({ start: Math.min(a.start, b.start), end: Math.max(a.end, b.end) })
