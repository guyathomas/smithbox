import { expect, test } from 'vitest'
import { intoFrozen, joined, rowsNow } from '../freeze'
import { draggedOf, isHeld, isPicked, pickedOf, placeOf, reachOf, wanted, type Items } from '../preview'
import type { Bar, Drag, Mark } from '../types'

const extent = { start: 0, end: 100 }
const edit = { move: true, start: true, end: true }
const bar = (id: number, start: number, end: number | null, more: Partial<Bar> = {}): Bar => ({
  id,
  row: 0,
  start,
  end,
  color: '',
  edit,
  selected: true,
  ...more,
})
const mark = (id: number, at: number, selected: Mark['selected'] = true): Mark => ({
  id,
  row: 0,
  at,
  color: 'red',
  selected,
})
const selected = (item: Bar | Mark) => !!item.selected
const bars = (...bars: Bar[]): Items => ({ bars, marks: [] })
const marks = (...marks: Mark[]): Items => ({ bars: [], marks })
const times = (items: Items, drag: Drag) =>
  draggedOf(items, drag, extent, selected).bars.map(({ start, end }) => [start, end])

test.for([
  // Start, end, distance and what comes out, as UpdateDrag does it with frames
  ['move', [10, 20], 3, [13, 23]],
  ['move', [10, null], 3, [13, null]],
  ['move', [10.4, 20.9], -3, [7.4, 17.9]],
  ['start', [10, 20], 3, [13, 20]],
  ['start', [10, 20], 30, [19, 20]],
  ['start', [10, null], 30, [40, null]],
  ['end', [10, 20], 3, [10, 23]],
  ['end', [10, 20], -30, [10, 11]],
  ['end', [10, null], 3, [10, null]],
  // Shorter than a frame: C# makes it longer, or moves its start the wrong way
  ['start', [10, 10.4], 2, [10, 10.4]],
  ['start', [10, 10.4], -2, [8, 10.4]],
  ['end', [10, 10.4], -2, [10, 10.4]],
  ['end', [10, 10.4], 2, [10, 12.4]],
] as const)('%s of %j by %d', ([kind, [start, end], by, expected]) => {
  const drag = { kind, id: 1, by, copy: false } as Drag
  const [now] = times(bars(bar(1, start, end)), drag)
  expect(now![0]).toBeCloseTo(expected[0])
  if (expected[1] === null) expect(now![1]).toBeNull()
  else expect(now![1]).toBeCloseTo(expected[1])
})

test('all that is selected goes, as far as it can be edited', () => {
  const items = bars(
    bar(1, 0, 10),
    bar(2, 20, 30, { selected: false }),
    bar(3, 40, 42),
    bar(4, 50, 60, { edit: undefined }),
    bar(5, 70, 80, { edit: { move: true } }),
  )
  expect(times(items, { kind: 'move', id: 1, by: 5, copy: false })).toEqual([
    [5, 15],
    [20, 30],
    [45, 47],
    [50, 60],
    [75, 85],
  ])
  // Each stops by itself
  expect(times(items, { kind: 'end', id: 1, by: -5 })).toEqual([
    [0, 5],
    [20, 30],
    [40, 41],
    [50, 60],
    [70, 80],
  ])
  const none = bars(bar(1, 0, 10, { selected: false }))
  expect(draggedOf(none, { kind: 'move', id: 1, by: 5, copy: false }, extent, selected).bars).toBe(none.bars)
})

test('the limits of a drag are those of what it moves', () => {
  const items: Items = {
    bars: [
      bar(1, 5, 90, { selected: false }),
      bar(2, 20, 30),
      bar(3, 10, 60, { edit: { end: true } }),
      bar(4, 40, null),
    ],
    marks: [mark(5, 35), mark(6, 50, 'some'), mark(7, 99, false)],
  }
  expect(reachOf(items, 'move')).toEqual({ start: 20, end: 50 })
  expect(reachOf(items, 'scale')).toEqual({ start: 20, end: 50 })
  expect(reachOf(items, 'end')).toEqual({ start: 10, end: 60 })
})

test('marks are scaled about the playhead and kept inside', () => {
  const items = marks(mark(1, 50), mark(2, 55), mark(3, 45), mark(4, 90), mark(5, 60, false))
  const drag: Drag = { kind: 'scale', id: 2, pivot: 50, factor: 1.5, copy: false }
  // 57.5 and 42.5 are halves: to the even one
  expect(draggedOf(items, drag, extent, selected).marks.map(({ at }) => at)).toEqual([50, 58, 42, 100, 60])
})

test('a copy leaves the original where it was', () => {
  const drag: Drag = { kind: 'move', id: 1, by: 5, copy: true }
  const { marks: shown } = draggedOf(marks(mark(1, 10), mark(2, 20, false)), drag, extent, selected)
  expect(shown.map(({ id, at, selected }) => [id, at, !!selected])).toEqual([
    [1, 10, false],
    [2, 20, false],
    [1, 15, true],
  ])
  const { bars: copied } = draggedOf(bars(bar(1, 10, 20)), drag, extent, selected)
  expect(copied).toMatchObject([
    { start: 10, dull: true, selected: false },
    { start: 15, selected: true },
  ])
})

test('of several keys in one mark those that aren’t selected stay', () => {
  const drag: Drag = { kind: 'move', id: 1, by: 5, copy: false }
  const { marks: shown } = draggedOf(marks(mark(1, 10, 'some')), drag, extent, selected)
  expect(shown.map(({ at, selected }) => [at, selected])).toEqual([
    [10, false],
    [15, true],
  ])
})

test('what was picked is shown as selected before Rust has answered', () => {
  const items: Items = {
    bars: [
      bar(1, 0, 10),
      bar(2, 20, 30, { selected: false, row: 1 }),
      bar(3, 20, 30, { selected: false, locked: true }),
    ],
    marks: [mark(4, 25, false), mark(5, 30, 'some')],
  }
  const chosen = (pick: Parameters<typeof wanted>[0]) => {
    const now = pickedOf(items, wanted(pick, items))
    return [...now.bars, ...now.marks].filter(({ selected }) => selected === true).map(({ id }) => id)
  }
  expect(chosen({ kind: 'only', id: 2 })).toEqual([2])
  expect(chosen({ kind: 'add', id: 2 })).toEqual([1, 2])
  expect(chosen({ kind: 'none' })).toEqual([])
  expect(chosen({ kind: 'toggle', id: 1 })).toEqual([])
  expect(chosen({ kind: 'toggle', id: 4 })).toEqual([1, 4])
  // Not all of them are selected, so the rest is added
  expect(chosen({ kind: 'toggle', id: 5 })).toEqual([1, 5])
  const box = (rows: [number, number], start: number, end: number, add = false) =>
    chosen({ kind: 'box', rows, span: { start, end }, add })
  expect(box([0, 1], 5, 22)).toEqual([1, 2])
  // A bar that is only touched by its end isn't in it, a mark on its edge is
  expect(box([0, 1], 10, 20)).toEqual([])
  expect(box([0, 0], 12, 25)).toEqual([4])
  expect(box([1, 1], 0, 100, true)).toEqual([1, 2])
})

test('a box takes a bar that ends before it begins where it is drawn', () => {
  const taken = (start: number, end: number) =>
    !!pickedOf(bars(bar(1, 50, 40, { selected: false })), {
      kind: 'box',
      rows: [0, 0],
      span: { start, end },
      add: false,
    }).bars[0]!.selected
  expect([taken(49, 55), taken(42, 48), taken(51, 55)]).toEqual([true, false, false])
})

test('what was picked has come when it is selected, whatever Rust selects with it', () => {
  const items = (...selected: number[]) =>
    bars(...[1, 2, 3].map((id) => bar(id, id * 10, id * 10 + 5, { selected: selected.includes(id) })))
  const box = { kind: 'box' as const, rows: [0, 0] as [number, number], span: { start: 0, end: 28 } }
  expect(isPicked(items(1), { kind: 'only', id: 2 })).toBe(false)
  expect(isPicked(items(2), { kind: 'only', id: 2 })).toBe(true)
  // Such as the keys that one mark stands for
  expect(isPicked(items(2, 3), { kind: 'only', id: 2 })).toBe(true)
  expect(isPicked(items(1), { kind: 'add', id: 1 })).toBe(true)
  expect(isPicked(items(1), { kind: 'remove', id: 1 })).toBe(false)
  expect(isPicked(items(2), { kind: 'remove', id: 1 })).toBe(true)
  expect(isPicked(items(2), { kind: 'none' })).toBe(false)
  expect(isPicked(items(), { kind: 'none' })).toBe(true)
  expect(isPicked(items(1), { ...box, add: false })).toBe(false)
  expect(isPicked(items(1, 2), { ...box, add: true })).toBe(true)
  // Nothing was in it
  expect(isPicked(items(1), { ...box, rows: [1, 1], add: false })).toBe(false)
  expect(isPicked(items(1), { ...box, rows: [1, 1], add: true })).toBe(true)
  expect(isPicked(marks(mark(1, 10, 'some')), { kind: 'only', id: 1 })).toBe(false)
})

test('what is held is known by its id, or by its place when the id is made of that', () => {
  const was = mark(1, 10)
  expect(isHeld(marks(mark(1, 25)), was)).toBe(true)
  expect(isHeld(marks(mark(2, 10)), was)).toBe(true)
  expect(isHeld(marks(mark(1, 10, false), mark(2, 20)), was)).toBe(false)
  // A copy of it that is dragged on at once, and the original
  expect(isHeld(marks(mark(1, 5, false), mark(1, 10)), was)).toBe(true)
  expect(isHeld(marks(mark(2, 20)), was)).toBeUndefined()
})

test('a toggle turns nothing round when the new items are there already', () => {
  const before = bars(bar(1, 0, 10, { selected: false }))
  const pick = wanted({ kind: 'toggle', id: 1 }, before)
  const after = bars(bar(1, 0, 10))
  expect(pickedOf(after, pick).bars).toBe(after.bars)
})

test('an item that comes back a little off is still where it was', () => {
  // 13 frames of a thirtieth of a second in 32 bits
  const at = Math.fround(13 * Math.fround(1 / 30)) * 30
  expect(at).not.toBe(13)
  expect(placeOf(mark(1, at))).toBe(placeOf(mark(1, 13)))
  expect(placeOf(mark(1, 13.1))).not.toBe(placeOf(mark(1, 13)))
  expect(placeOf(bar(1, 0, 0))).not.toBe(placeOf(bar(1, 0, null)))
})

test('during a drag items keep their rows, whatever rows Rust makes of them', () => {
  const rows = ['a/0', 'b/0'].map((id) => ({ id, label: id }))
  const frozen = { rows, items: { bars: [bar(1, 0, 10), bar(2, 0, 10, { row: 1 })], marks: [] }, extent }
  expect(intoFrozen(frozen, frozen.items, rows)).toBe(frozen.items)
  // A second lane for `a`, and an event that the view has just come to
  const now = ['a/0', 'a/1', 'b/0'].map((id) => ({ id, label: id }))
  const later: Items = {
    bars: [bar(1, 5, 15, { row: 1 }), bar(2, 0, 10, { row: 2 }), bar(3, 90, 95, { row: 2 }), bar(4, 0, 1, { row: 1 })],
    marks: [],
  }
  expect(intoFrozen(frozen, later, now).bars.map(({ id, row, start }) => [id, row, start])).toEqual([
    [1, 0, 5],
    [2, 1, 0],
    [3, 1, 90],
  ])
  expect(rowsNow(rows, now, [0, 0])).toEqual([0, 0])
  expect(rowsNow(rows, now, [0, 1])).toEqual([0, 2])
  // Not one that is shown nowhere, when a row is gone
  expect(rowsNow(rows, now.slice(2), [0, 1])).toEqual([0, 0])
  expect(rowsNow(rows, now.slice(2), [0, 0])).toBeUndefined()
  expect(joined({ start: 0, end: 50 }, { start: -5, end: 20 })).toEqual({ start: -5, end: 50 })
})
