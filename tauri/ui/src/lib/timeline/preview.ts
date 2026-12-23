/** The bars and marks as they are shown while something is picked or dragged that Rust hasn't confirmed yet. */
import { scaled, type Span } from './axis'
import type { Bar, Drag, ItemId, Mark, Picked } from './types'

export interface Items {
  bars: readonly Bar[]
  marks: readonly Mark[]
}

/** What was picked, as a result: applied again to newer items it must not turn anything round. */
export type Wanted = Exclude<Picked, { kind: 'toggle' }> | { kind: 'remove'; id: ItemId }

export function wanted(pick: Picked, { bars, marks }: Items): Wanted {
  if (pick.kind !== 'toggle') return pick
  const { id } = pick
  const on =
    bars.some((bar) => bar.id === id && bar.selected) || marks.some((one) => one.id === id && one.selected === true)
  return { kind: on ? 'remove' : 'add', id }
}

export function pickedOf({ bars, marks }: Items, pick: Wanted): Items {
  const chosen = (item: Bar | Mark): boolean | undefined => {
    if (pick.kind === 'none') return false
    if (pick.kind !== 'box') {
      if (item.id === pick.id) return pick.kind !== 'remove'
      return pick.kind === 'only' ? false : undefined
    }
    const { rows, span, add } = pick
    const over =
      'at' in item
        ? item.at >= span.start && item.at <= span.end
        : item.start < span.end && (item.end ?? Infinity) > span.start
    return (over && item.row >= rows[0] && item.row <= rows[1]) || (add ? undefined : false)
  }
  return {
    bars: change(bars, (bar) => {
      const selected = bar.locked ? undefined : chosen(bar)
      // Which one is the first of several only Rust knows
      return selected === undefined || selected === !!bar.selected ? bar : { ...bar, selected, primary: false }
    }),
    marks: change(marks, (mark) => {
      const selected = chosen(mark)
      return selected === undefined || selected === (mark.selected ?? false) ? mark : { ...mark, selected }
    }),
  }
}

/** The same array when nothing in it changes. */
function change<T>(items: readonly T[], to: (item: T) => T): readonly T[] {
  let different = false
  const changed = items.map((item) => {
    const now = to(item)
    if (now !== item) different = true
    return now
  })
  return different ? changed : items
}

/** What `drag` makes of the items for which `moves` is true. */
export function draggedOf(
  { bars, marks }: Items,
  drag: Drag,
  extent: Span,
  moves: (item: Bar | Mark) => boolean,
): Items {
  const copy = 'copy' in drag && drag.copy
  const copies: { bars: Bar[]; marks: Mark[] } = { bars: [], marks: [] }
  const nextBars = change(bars, (bar) => {
    const now = moves(bar) ? barTo(bar, drag) : bar
    if (now === bar || !copy) return now
    copies.bars.push({ ...now, selected: true })
    return { ...bar, selected: false, dull: true }
  })
  const nextMarks = change(marks, (mark) => {
    const now = moves(mark) ? markTo(mark, drag, extent) : mark
    if (now === mark) return mark
    // Of several keys at one time, those that aren't selected stay
    if (!copy && mark.selected !== 'some') return now
    copies.marks.push({ ...now, selected: true })
    return copy ? { ...mark, selected: false, color: 'var(--kit-muted)' } : { ...mark, selected: false }
  })
  return {
    bars: copies.bars.length ? [...nextBars, ...copies.bars] : nextBars,
    marks: copies.marks.length ? [...nextMarks, ...copies.marks] : nextMarks,
  }
}

/** From the first to the last of what a drag moves. What has no end counts with its start. */
export function reachOf({ bars, marks }: Items, kind: Drag['kind']): Span {
  const part = kind === 'scale' ? 'move' : kind
  const reach = { start: Infinity, end: -Infinity }
  const add = (start: number, end: number) => {
    reach.start = Math.min(reach.start, start)
    reach.end = Math.max(reach.end, end)
  }
  for (const { selected, edit, start, end } of bars) if (selected && edit?.[part]) add(start, end ?? start)
  for (const { selected, at } of marks) if (selected) add(at, at)
  return reach
}

function barTo(bar: Bar, drag: Drag): Bar {
  if (drag.kind === 'scale' || !bar.edit?.[drag.kind]) return bar
  const { start, end } = bar
  const { by } = drag
  if (drag.kind === 'move') return { ...bar, start: start + by, end: end === null ? null : end + by }
  // At least a frame is left of each, but none that was shorter gets longer by it
  if (drag.kind === 'start')
    return { ...bar, start: end === null ? start + by : Math.min(start + by, Math.max(end - 1, start)) }
  return end === null ? bar : { ...bar, end: Math.max(end + by, Math.min(start + 1, end)) }
}

function markTo(mark: Mark, drag: Drag, extent: Span): Mark {
  if (drag.kind === 'scale') return { ...mark, at: scaled(mark.at, drag.pivot, drag.factor, extent) }
  return drag.kind === 'move' ? { ...mark, at: mark.at + drag.by } : mark
}

/**
 * Where an item is, to a thousandth of a frame: Rust stores seconds with less precision, so a frame may come back a little
 * off.
 */
export function placeOf(item: Bar | Mark): string {
  const near = (at: number | null) => (at === null ? '' : Math.round(at * 1000))
  return 'at' in item ? `${item.row} ${near(item.at)}` : `${item.row} ${near(item.start)} ${near(item.end)}`
}
