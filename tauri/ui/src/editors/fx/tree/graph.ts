/** What part of a curve its graph shows, and the numbers on its axes. */
import type { ShownFxCurve } from '../../../bindings/ed-fx/ui_tree'

export interface Range {
  low: number
  high: number
}
export interface Area {
  time: Range
  value: Range
}

export const colors = ['#e5534b', '#4fa956', '#4a90e8', '#9a8fb0']
export const names = (isColor: boolean) => (isColor ? ['R', 'G', 'B', 'A'] : ['X', 'Y', 'Z', 'W'])

/** The whole curve with the bands around it, and some room above and below. */
export function areaOf({ graph }: ShownFxCurve): Area {
  const all = [...graph.lines, ...graph.bands.flatMap(({ low, high }) => [low, high])].flat()
  const low = all.reduce((least, value) => Math.min(least, value), all[0] ?? 0)
  const high = all.reduce((most, value) => Math.max(most, value), all[0] ?? 1)
  const room = Math.max((high - low) * 0.1, 0.05)
  return { time: { low: 0, high: graph.span }, value: { low: low - room, high: high + room } }
}

export function zoomed({ low, high }: Range, at: number, factor: number): Range {
  const next = { low: at - (at - low) * factor, high: at + (high - at) * factor }
  // Closer the lines have no more points, and floats no more places
  return next.high - next.low < Math.max(Math.abs(at), 1) * 1e-5 ? { low, high } : next
}
export const moved = ({ low, high }: Range, by: number): Range => ({ low: low + by, high: high + by })

/** Round numbers inside of a range, about as many as wanted. */
export function ticks({ low, high }: Range, wanted: number): number[] {
  const rough = (high - low) / Math.max(wanted, 1)
  if (!(rough > 0) || !Number.isFinite(rough)) return []
  const power = 10 ** Math.floor(Math.log10(rough))
  const step = power * ([1, 2, 5].find((size) => size * power >= rough) ?? 10)
  // Floats miss the numbers at the ends by a little
  const first = Math.ceil(low / step - 1e-6)
  const count = Math.floor(high / step + 1e-6) - first + 1
  return Array.from({ length: count }, (_, index) => Number(((first + index) * step).toPrecision(12)))
}

/** What the pointer sets has as many digits as a pixel makes a difference for. */
export function rounded(value: number, { low, high }: Range, pixels: number): number {
  const digits = Math.min(Math.max(1 - Math.floor(Math.log10((high - low) / Math.max(pixels, 1))), 0), 12)
  return Number(value.toFixed(digits))
}
