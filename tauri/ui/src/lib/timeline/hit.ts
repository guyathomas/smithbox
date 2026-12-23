/** What is where on the timeline, in pixels from its upper left corner. */
import type { Axis, Span } from './axis'
import { AROUND, EDGE, FOLD, INDENT, LEAST_BAR, MARK, PIN } from './sizes'
import type { Bar, Hit, Mark, Pin, Row } from './types'

export interface Layout {
  axis: Axis
  extent: Span
  /** Pixels in a rem. */
  rem: number
  /** The width of the column of names. */
  gutter: number
  /** Where the track begins: after the names and a margin. */
  left: number
  /** Where the timeline ends, before the scrollbar. */
  right: number
  ruler: number
  /** The height of a row. */
  line: number
  /** The height of the rows that are seen, and how far they are scrolled. */
  height: number
  top: number
  rows: readonly Row[]
  bars: readonly Bar[]
  marks: readonly Mark[]
  pins: readonly Pin[]
}

/** Where a bar is drawn, from the start of the track. Undefined: all of it is outside of what can be shown. */
export function edgesOf(
  { start, end }: Bar,
  { axis, extent, rem }: Pick<Layout, 'axis' | 'extent' | 'rem'>,
): [from: number, to: number] | undefined {
  const until = end ?? Infinity
  // What has no length is seen on the first frame, but not on the one after the last
  if (start >= extent.end || (start < extent.start && until <= extent.start)) return undefined
  const from = axis.toX(Math.max(start, extent.start))
  return [from, Math.max(axis.toX(Math.min(until, extent.end)), from + LEAST_BAR * rem)]
}

export function hitTest(layout: Layout, x: number, y: number): Hit | undefined {
  const { axis, gutter, left, right, ruler, line, height, top, rows } = layout
  if (x < 0 || x >= right || y < 0 || y >= ruler + height) return undefined
  const at = axis.toTime(x - left)
  if (y < ruler) return x < gutter ? undefined : { on: 'ruler', at, pin: pinAt(layout, x - left)?.id }
  const down = y - ruler + top
  const row = Math.floor(down / line)
  if (x < gutter) return row < rows.length ? { on: 'label', row } : undefined
  if (row >= rows.length) return { on: 'below', at }
  const mark = markAt(layout, x - left, down)
  if (mark) return { on: 'mark', mark, row: mark.row, at, selected: mark.selected === true }
  const found = barAt(layout, x - left, row)
  if (found) return { on: 'bar', ...found, row, at, selected: !!found.bar.selected }
  return { on: 'track', row, at }
}

function pinAt({ axis, pins, rem }: Layout, x: number): Pin | undefined {
  let best = PIN * rem
  let found: Pin | undefined
  for (const pin of pins) {
    const far = Math.abs(axis.toX(pin.at) - x)
    if (far >= best) continue
    best = far
    found = pin
  }
  return found
}

/** The nearest, not the one on top. */
function markAt({ axis, marks, line, rem }: Layout, x: number, y: number): Mark | undefined {
  let best = Infinity
  let found: Mark | undefined
  for (const mark of marks) {
    const down = Math.abs((mark.row + 0.5) * line - y)
    const reach = ((mark.size ?? MARK) + AROUND) * rem
    if (down > reach) continue
    const far = Math.hypot(axis.toX(mark.at) - x, down)
    if (far <= reach && far < best) {
      best = far
      found = mark
    }
  }
  return found
}

/**
 * The one on top. An end is hit a little inside, at most in a third of the bar, so that a short one can still be moved, and a
 * little outside, where no other bar is.
 */
function barAt(layout: Layout, x: number, row: number): { bar: Bar; part: 'start' | 'middle' | 'end' } | undefined {
  const { extent, rem, bars } = layout
  const edge = EDGE * rem
  let beside: { bar: Bar; part: 'start' | 'end' } | undefined
  let nearest = edge
  for (let index = bars.length - 1; index >= 0; index--) {
    const bar = bars[index]!
    if (bar.row !== row) continue
    const edges = edgesOf(bar, layout)
    if (!edges) continue
    const [from, to] = edges
    if (x < from - edge || x > to + edge) continue
    // An end that is cut off or open isn't where the bar is seen to end
    const start = !!bar.edit?.start && !bar.locked && bar.start >= extent.start
    const end = !!bar.edit?.end && !bar.locked && bar.end !== null && bar.end <= extent.end
    if (x >= from && x <= to) {
      const zone = Math.min(edge, (to - from) / 3)
      return { bar, part: start && x < from + zone ? 'start' : end && x > to - zone ? 'end' : 'middle' }
    }
    const far = x < from ? from - x : x - to
    if (far >= nearest || !(x < from ? start : end)) continue
    nearest = far
    beside = { bar, part: x < from ? 'start' : 'end' }
  }
  return beside
}

/** Whether a press on the name of this row is on its arrow. */
export function onArrow({ rem }: Pick<Layout, 'rem'>, { depth = 0, open }: Row, x: number): boolean {
  return open !== undefined && x < (depth * INDENT + FOLD) * rem + 4
}
