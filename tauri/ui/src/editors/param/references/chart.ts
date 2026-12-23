/** Round numbers between two others, about `count` of them and at least `least` apart. */
export function ticks(min: number, max: number, count: number, least = 0): number[] {
  const span = max - min
  if (!(span > 0)) return [min]
  const rough = span / Math.max(1, count)
  const power = 10 ** Math.floor(Math.log10(rough))
  const step = Math.max(least, ([1, 2, 5].find((part) => part * power >= rough) ?? 10) * power)
  const first = Math.ceil(min / step)
  const last = Math.floor(max / step)
  // The sums aren't exact: 0.30000000000000004. Very long numbers become equal by that
  const all = Array.from({ length: Math.max(0, last - first + 1) }, (_, at) => (first + at) * step)
  return [...new Set(all.map((tick) => Number(tick.toPrecision(12))))]
}

const compact = new Intl.NumberFormat('en-US', { notation: 'compact', maximumFractionDigits: 3 })

/** One style for all numbers of an axis: 20K when it goes that far. */
export function axisTexts(numbers: number[]): string[] {
  const isLong = numbers.some((number) => Math.abs(number) >= 10_000)
  return numbers.map((number) => (isLong ? compact.format(number) : String(number)))
}

/** Without the digits that come from the arithmetic. */
export const valueText = (value: number) => String(Number(value.toPrecision(9)))

/**
 * The line through values that are one step apart, as the `d` of a path. A line with more points than pixels has the least
 * and the greatest value of each pixel.
 */
export function linePath(values: readonly number[], width: number, y: (value: number) => number): string {
  const last = values.length - 1
  const x = (at: number) => (at / Math.max(1, last)) * width
  const points: string[] = []
  const add = (at: number) => points.push(`${x(at).toFixed(1)},${y(values[at]!).toFixed(1)}`)
  const each = values.length / Math.max(1, width)
  if (each <= 2) values.forEach((_, at) => add(at))
  else {
    for (let from = 0; from <= last;) {
      const to = Math.min(values.length, Math.max(from + 1, Math.floor((Math.floor(from / each) + 1) * each)))
      let [least, greatest] = [from, from]
      for (let at = from; at < to; at++) {
        if (values[at]! < values[least]!) least = at
        if (values[at]! > values[greatest]!) greatest = at
      }
      add(Math.min(least, greatest))
      if (least !== greatest) add(Math.max(least, greatest))
      from = to
    }
    add(last)
  }
  return `M${points.join('L')}`
}
