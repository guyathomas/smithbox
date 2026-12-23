/**
 * The time axis: what is seen, and how zoom, pan and the ruler work. Times are frames, not always whole; Rust turns them
 * into seconds.
 */
export interface Span {
  start: number
  end: number
}

/** What is seen. Kept in time and never in pixels, so a new width or extent doesn't move the picture. */
export interface View {
  start: number
  span: number
}

/** The view on a track of `width` pixels. */
export interface Axis {
  view: View
  width: number
  /** Frames in a pixel. */
  perPixel: number
  /** Pixels from where the track begins. */
  toX(at: number): number
  toTime(x: number): number
}

/** The closest zoom, as in the C# Animation Editor. */
export const CLOSEST = 5

export const clamp = (value: number, low: number, high: number) => Math.min(Math.max(value, low), Math.max(low, high))

const lengthOf = ({ start, end }: Span) => Math.max(end - start, 1)

export function axisOf(view: View, width: number): Axis {
  const perPixel = view.span / Math.max(width, 1)
  return {
    view,
    width,
    perPixel,
    toX: (at) => (at - view.start) / perPixel,
    toTime: (x) => view.start + x * perPixel,
  }
}

/** Inside of `extent`, which is everything there is and may begin below 0. "Everything" is always the farthest zoom. */
export function clampView({ start, span }: View, extent: Span): View {
  const all = lengthOf(extent)
  const shown = clamp(span, Math.min(CLOSEST, all), all)
  return { start: clamp(start, extent.start, extent.end - shown), span: shown }
}

export const fit = (extent: Span): View => clampView({ start: extent.start, span: Infinity }, extent)

export const isAll = (view: View, extent: Span): boolean => view.span >= lengthOf(extent)

export const fitTo = (what: Span, margin: number, extent: Span): View =>
  clampView({ start: what.start - margin, span: what.end - what.start + 2 * margin }, extent)

/** The time `at` stays where it is on the screen. A factor below 1 comes closer. */
export function zoomAt(view: View, at: number, factor: number, extent: Span): View {
  const { span } = clampView({ start: view.start, span: view.span * factor }, extent)
  return clampView({ start: at - (at - view.start) * (span / view.span), span }, extent)
}

export const pan = (view: View, by: number, extent: Span): View =>
  clampView({ start: view.start + by, span: view.span }, extent)

/** After the extent changed: the picture stays, unless more than half of it would be empty. */
export function stay(view: View, extent: Span): View {
  const inside = Math.min(view.start + view.span, extent.end) - Math.max(view.start, extent.start)
  return isAll(view, extent) || inside < view.span / 2 ? clampView(view, extent) : view
}

export const sees = (view: View, at: number): boolean => at >= view.start && at <= view.start + view.span

/** While playing: a page on, with the playhead at the left edge. */
export const follow = (view: View, at: number, extent: Span): View =>
  sees(view, at) ? view : clampView({ start: at, span: view.span }, extent)

/** No further than it has to; in the middle when it is far away. Of what is longer than the view, the start. */
export function reveal(view: View, what: Span, extent: Span): View {
  const end = view.start + view.span
  if (what.start >= view.start && what.end <= end) return view
  const long = what.end - what.start > view.span
  const near = what.end > view.start - view.span / 2 && what.start < end + view.span / 2
  let start = (what.start + what.end - view.span) / 2
  if (long) start = what.start
  else if (near) start = what.start < view.start ? what.start : what.end - view.span
  return clampView({ start, span: view.span }, extent)
}

/** Frames between labels: the first step that keeps them `least` pixels apart, then multiples of the last one. */
export function tickStep({ perPixel }: Axis, steps: readonly number[], least: number): number {
  const found = steps.find((step) => step / perPixel >= least)
  if (found) return found
  const last = steps.at(-1) ?? 1
  return last * Math.ceil((least * perPixel) / last)
}

/** The multiples of `step` that are seen. */
export function ticks({ view }: Axis, step: number, extent: Span): number[] {
  const first = Math.ceil(Math.max(view.start, extent.start) / step)
  const last = Math.floor(Math.min(view.start + view.span, extent.end) / step)
  // Without + 0 the first one could be -0, which reads as "-0"
  return Array.from({ length: Math.max(last - first + 1, 0) }, (_, index) => (first + index) * step + 0)
}

/** Half to even, as MathF.Round, so that a drag ends on the frame that the C# program gives. */
export function roundEven(value: number): number {
  const low = Math.floor(value)
  const rest = value - low
  return (rest < 0.5 || (rest === 0.5 && low % 2 === 0) ? low : low + 1) + 0
}

/**
 * How far a group may be moved without leaving `inside`: it stops as one and keeps its spacing. What is outside already may
 * stay there, but goes no further.
 */
export const clampGroup = (by: number, group: Span, inside: Span): number =>
  clamp(by, Math.min(inside.start - group.start, 0), Math.max(inside.end - group.end, 0))

/** How much a drag from one time to another stretches what is around `pivot`. Nothing is ever mirrored. */
export const scaleFactor = (pivot: number, from: number, to: number): number =>
  Math.max((to - pivot) / (from - pivot), 0)

export const scaled = (at: number, pivot: number, factor: number, inside: Span): number =>
  clamp(roundEven(pivot + (at - pivot) * factor), inside.start, inside.end)

/**
 * Lanes for items that would cover each other: for each its lane, the first that is free. They have to be in the order of
 * their starts. A lane is busy for at least `least` frames, and for ever when an item has no end.
 */
export function packLanes(
  items: readonly { start: number; end: number | null }[],
  tolerance: number,
  least: number,
): number[] {
  const busy: number[] = []
  return items.map(({ start, end }) => {
    let lane = busy.findIndex((until) => until <= start + tolerance)
    if (lane < 0) lane = busy.length
    busy[lane] = end === null ? Infinity : Math.max(end, start + least)
    return lane
  })
}
