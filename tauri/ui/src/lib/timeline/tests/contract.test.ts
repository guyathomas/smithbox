/** The timeline and `sb_contract::timeline` mean the same. */
import { expect, test } from 'vitest'
import type { TimelineBar, TimelineMark, TimelineRow } from '$lib/api'
import type { TimelineProps } from '..'
import { pickedOf } from '../preview'
import { bar, mark } from './stage'

test('what Rust makes fits', () => {
  // `pnpm check` looks at this
  const made: { rows: TimelineRow[]; bars: TimelineBar[]; marks: TimelineMark[] } = { rows: [], bars: [], marks: [] }
  const props: Pick<TimelineProps<string>, 'rows' | 'bars' | 'marks'> = made
  expect(props).toBe(made)
})

// The same cases as in crates/sb-contract/tests/types.rs
test('what a box takes', () => {
  const pick = { kind: 'box' as const, rows: [0, 0] as [number, number], span: { start: 10, end: 20 }, add: false }
  const bars = (...spans: [number, number | null][]) =>
    pickedOf({ bars: spans.map(([start, end], id) => bar(id, 0, start, end)), marks: [] }, pick).bars.map(
      ({ selected }) => !!selected,
    )
  const [endless, late] = [null, 30]
  expect(bars([0, 10], [0, 10.5], [19.5, late], [20, late], [5, endless], [20, endless])).toEqual([
    false,
    true,
    true,
    false,
    true,
    false,
  ])
  expect(bars([15, 3], [10, 3], [15, 15])).toEqual([true, false, true])
  const marks = [9.9, 10, 20, 20.1].map((at, id) => mark(id, 0, at))
  expect(pickedOf({ bars: [], marks }, pick).marks.map(({ selected }) => !!selected)).toEqual([
    false,
    true,
    true,
    false,
  ])
})
