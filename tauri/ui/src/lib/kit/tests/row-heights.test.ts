import { expect, test } from 'vitest'
import { RowHeights } from '../row-heights.svelte'

test('wrapped rows preserve offsets and drag targets when measured out of order or resized', () => {
  const heights = new RowHeights(20, 12.5)
  const actual = Array<number>(20).fill(12.5)
  for (const [index, size] of [
    [4, 25],
    [17, 56.5],
    [0, 100],
    [4, 12.5],
    [19, 50],
    [17, 27.5],
    [0, 1],
  ] as const) {
    const next = Math.max(size, 12.5)
    expect(heights.measure(index, size)).toBe(next - actual[index]!)
    actual[index] = next
    let position = 0
    for (const [at, value] of actual.entries()) {
      expect(heights.offset(at)).toBe(position)
      expect(heights.indexAt(position)).toBe(at)
      expect(heights.height(at)).toBe(value)
      position += value
      expect(heights.indexAt(position - 0.25)).toBe(at)
    }
    expect(heights.offset(20)).toBe(position)
    expect(heights.indexAt(position + 25)).toBe(22)
  }
})

test('an empty list and rows far apart only store heights that differ from the estimate', () => {
  const blank = new RowHeights(0, 20)
  expect(blank.measure(0, 23)).toBe(0)
  expect(blank.indexAt(0)).toBe(0)
  const rows = new RowHeights(1_000_000, 20)
  rows.measure(1, 30)
  rows.measure(999_998, 80)
  expect(rows.offset(999_999)).toBe(20_000_050)
  expect(rows.indexAt(20_000_049)).toBe(999_998)
  expect(rows.indexAt(20_000_050)).toBe(999_999)
  expect(rows.measure(999_998, Number.NaN)).toBe(0)
  expect(rows.measure(999_998, 0)).toBe(0)
  expect(rows.offset(1_000_000)).toBe(20_000_070)
})

test('unsigned low bits cover the entire range of array indices', () => {
  expect(() => new RowHeights(2 ** 32, 20)).toThrow(RangeError)
  const rows = new RowHeights(2 ** 32 - 1, 20)
  expect(rows.measure(0.5, 50)).toBe(0)
  expect(rows.measure(2 ** 31 - 1, 25)).toBe(5)
  expect(rows.offset(2 ** 31)).toBe(20 * 2 ** 31 + 5)
  expect(rows.indexAt(20 * 2 ** 31 + 4)).toBe(2 ** 31 - 1)
})
