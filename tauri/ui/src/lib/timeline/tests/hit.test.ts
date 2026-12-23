import { expect, test } from 'vitest'
import { axisOf } from '../axis'
import { hitTest, onArrow, type Layout } from '../hit'
import type { Bar, Mark } from '../types'

/** 10 pixels a frame from frame 0 on; names 100 pixels wide, a margin of 6, a ruler of 24 and rows of 22. */
const layout = (more: Partial<Layout> = {}): Layout => ({
  axis: axisOf({ start: 0, span: 80 }, 800),
  extent: { start: 0, end: 100 },
  rem: 14,
  gutter: 100,
  left: 106,
  right: 912,
  ruler: 24,
  line: 22,
  height: 200,
  top: 0,
  rows: ['a', 'b', 'c', 'd'].map((id) => ({ id, label: id })),
  bars: [],
  marks: [],
  pins: [],
  ...more,
})
const edit = { move: true, start: true, end: true }
const bar = (start: number, end: number | null, more: Partial<Bar> = {}): Bar => ({
  id: `${start}`,
  row: 0,
  start,
  end,
  color: 'red',
  edit,
  ...more,
})
const x = (at: number) => 106 + at * 10
const row = (index: number) => 24 + index * 22 + 11

test('the parts of a timeline', () => {
  const all = layout({ rows: [{ id: 'a', label: 'a' }] })
  expect(hitTest(all, 50, 10)).toBeUndefined()
  expect(hitTest(all, x(20), 10)).toEqual({ on: 'ruler', at: 20, pin: undefined })
  expect(hitTest(all, 50, row(0))).toEqual({ on: 'label', row: 0 })
  expect(hitTest(all, 50, row(1))).toBeUndefined()
  expect(hitTest(all, x(20), row(0))).toEqual({ on: 'track', row: 0, at: 20 })
  expect(hitTest(all, x(20), row(1))).toEqual({ on: 'below', at: 20 })
  // The scrollbar, and the pane below
  expect(hitTest(all, 912, row(0))).toBeUndefined()
  expect(hitTest(all, x(20), 224)).toBeUndefined()
})

test('what is scrolled under the ruler or the names is not hit', () => {
  const scrolled = layout({ top: 15, bars: [bar(0, 20)], axis: axisOf({ start: 10, span: 80 }, 800) })
  expect(hitTest(scrolled, 200, 20)?.on).toBe('ruler')
  expect(hitTest(scrolled, 200, 28)?.on).toBe('bar')
  expect(hitTest(scrolled, 200, 40)).toMatchObject({ on: 'track', row: 1 })
  expect(hitTest(scrolled, 60, 28)?.on).toBe('label')
})

test.for([
  // The bar is from 200 to 300 pixels
  [-6, undefined],
  [-4, 'start'],
  [0, 'start'],
  [4, 'start'],
  [6, 'middle'],
  [94, 'middle'],
  [96, 'end'],
  [104, 'end'],
  [106, undefined],
] as const)('the ends of a bar: %d pixels from its start', ([by, part]) => {
  const hit = hitTest(layout({ bars: [bar(20, 30)] }), x(20) + by, row(0))
  expect(hit?.on === 'bar' ? hit.part : undefined).toBe(part)
})

test.for([
  // One frame, as C# can only resize it
  [10, 1, 'start'],
  [10, 5, 'middle'],
  [10, 9, 'end'],
  // Three pixels are drawn at least
  [0, 1.5, 'middle'],
  [0, 4, 'end'],
] as const)('a bar of %d pixels can be moved: at %d', ([wide, by, part]) => {
  const hit = hitTest(layout({ bars: [bar(20, 20 + wide / 10)] }), x(20) + by, row(0))
  expect(hit).toMatchObject({ on: 'bar', part })
})

test('there is no end to drag where a bar is cut off, open or not to be edited', () => {
  const parts = (one: Bar, more: Partial<Layout> = {}) => {
    const [from, to] = [Math.max(one.start, 0), Math.min(one.end ?? 100, 100)]
    const all = layout({ axis: axisOf({ start: 0, span: 100 }, 800), bars: [one], ...more })
    return [from * 8 + 1, to * 8 - 1].map((at) => {
      const hit = hitTest(all, 106 + at, row(0))
      return hit?.on === 'bar' && hit.part
    })
  }
  expect(parts(bar(20, 30))).toEqual(['start', 'end'])
  expect(parts(bar(20, null))).toEqual(['start', 'middle'])
  expect(parts(bar(20, 130))).toEqual(['start', 'middle'])
  expect(parts(bar(-5, 30))).toEqual(['middle', 'end'])
  expect(parts(bar(20, 30, { edit: { end: true, move: true } }))).toEqual(['middle', 'end'])
  expect(parts(bar(20, 30, { edit: undefined }))).toEqual(['middle', 'middle'])
  expect(parts(bar(20, 30, { locked: true }))).toEqual(['middle', 'middle'])
})

test('what is outside of what can be shown is hit nowhere, not even at the edge', () => {
  // As in the Time Act Editor without the frames outside of playback
  const at = (one: Bar, frame: number) => hitTest(layout({ bars: [one] }), x(frame) + 1, row(0))?.on
  const end = { extent: { start: 0, end: 60 } }
  expect(at(bar(-12, -4), 0)).toBe('track')
  expect(at(bar(-12, 0), 0)).toBe('track')
  expect(hitTest(layout({ bars: [bar(70, 75)], ...end }), x(60) + 1, row(0))?.on).toBe('track')
  expect(hitTest(layout({ bars: [bar(60, null)], ...end }), x(60) + 1, row(0))?.on).toBe('track')
  // These reach into it, or have no length and are drawn all the same
  expect(at(bar(-12, 0.1), 0)).toBe('bar')
  expect(at(bar(0, 0), 0)).toBe('bar')
  expect(at(bar(20, 10), 20)).toBe('bar')
})

test('the bar on top is hit, and one beside a bar only where no bar is', () => {
  const bars = [bar(10, 40, { id: 'under' }), bar(20, 30, { id: 'over' }), bar(30.2, 50, { id: 'next', row: 1 })]
  const id = (at: number, line: number) => {
    const hit = hitTest(layout({ bars }), x(at), row(line))
    return hit?.on === 'bar' ? hit.bar.id : undefined
  }
  expect(id(25, 0)).toBe('over')
  expect(id(35, 0)).toBe('under')
  // Outside of `over`, but `under` is there
  expect(id(30.3, 0)).toBe('under')
  const touching = layout({ bars: [bar(10, 20, { id: 'a' }), bar(20.2, 30, { id: 'b' })] })
  const at = (pixels: number) => hitTest(touching, x(20) + pixels, row(0))
  expect(at(0.5)).toMatchObject({ bar: { id: 'a' }, part: 'end' })
  expect(at(1.5)).toMatchObject({ bar: { id: 'b' }, part: 'start' })
})

test('the nearest mark is hit, before the bars', () => {
  const mark = (id: string, at: number, more: Partial<Mark> = {}): Mark => ({ id, row: 1, at, color: 'red', ...more })
  const all = layout({
    marks: [mark('a', 20), mark('b', 20.5), mark('c', 60, { size: 1 })],
    bars: [bar(0, 100, { row: 1 })],
  })
  const id = (pixels: number, y = row(1)) => {
    const hit = hitTest(all, x(20) + pixels, y)
    return hit?.on === 'mark' ? hit.mark.id : hit?.on
  }
  expect(id(2)).toBe('a')
  expect(id(3)).toBe('b')
  // Four pixels and three around it
  expect(id(-7)).toBe('a')
  expect(id(-7.5)).toBe('bar')
  expect(id(0, row(1) - 7)).toBe('a')
  expect(id(400 + 16)).toBe('c')
})

test('a mark without a time is nowhere', () => {
  expect(hitTest(layout({ marks: [{ id: 1, row: 0, at: NaN, color: 'red' }] }), x(5), row(0))?.on).toBe('track')
})

test('only a mark that is selected as a whole counts as selected', () => {
  const of = (selected?: boolean | 'some') =>
    hitTest(layout({ marks: [{ id: 1, row: 0, at: 5, color: 'red', selected }] }), x(5), row(0))
  expect(of(true)).toMatchObject({ selected: true })
  expect(of('some')).toMatchObject({ selected: false })
  expect(of()).toMatchObject({ selected: false })
})

test('pins on the ruler', () => {
  const all = layout({ pins: [{ id: 'end', at: 40 }] })
  const pin = (pixels: number) => (hitTest(all, x(40) + pixels, 10) as { pin?: string }).pin
  expect(pin(-7)).toBe('end')
  expect(pin(7)).toBe('end')
  expect(pin(-9)).toBeUndefined()
  expect(hitTest(all, x(40), row(0))?.on).toBe('track')
})

test('the arrow of a row', () => {
  const at = (x: number, depth: number, open?: boolean) => onArrow({ rem: 14 }, { id: 'a', label: 'a', depth, open }, x)
  expect(at(10, 0, true)).toBe(true)
  expect(at(20, 0, true)).toBe(false)
  expect(at(40, 2, false)).toBe(true)
  expect(at(10, 0)).toBe(false)
})
