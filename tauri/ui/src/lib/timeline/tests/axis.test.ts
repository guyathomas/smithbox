import { expect, test } from 'vitest'
import {
  axisOf,
  clampGroup,
  clampView,
  fit,
  fitTo,
  follow,
  packLanes,
  pan,
  reveal,
  roundEven,
  scaled,
  scaleFactor,
  stay,
  ticks,
  tickStep,
  zoomAt,
  type Span,
} from '../axis'

const clip: Span = { start: 0, end: 300 }
/** Time Act: ten frames beside everything, and events before the start. */
const padded: Span = { start: -25, end: 110 }

test('time and pixels', () => {
  const axis = axisOf({ start: -10, span: 100 }, 1000)
  expect(axis.toX(-10)).toBe(0)
  expect(axis.toX(0)).toBe(100)
  expect(axis.toTime(1000)).toBe(90)
  expect(axis.perPixel).toBe(0.1)
})

test.for([
  ['5 frames at least', { start: 40, span: 1 }, clip, { start: 40, span: 5 }],
  ['everything at most', { start: 40, span: 900 }, clip, { start: 0, span: 300 }],
  ['a clip shorter than that', { start: 1, span: 1 }, { start: 0, end: 3 }, { start: 0, span: 3 }],
  ['a clip of one frame', { start: 0, span: 1 }, { start: 0, end: 0 }, { start: 0, span: 1 }],
  ['not past the end', { start: 280, span: 100 }, clip, { start: 200, span: 100 }],
  ['not before the start, which may be below 0', { start: -90, span: 50 }, padded, { start: -25, span: 50 }],
] as const)('limits of the view: %s', ([, view, extent, expected]) => {
  expect(clampView(view, extent)).toEqual(expected)
})

test('fit shows everything, or a selection with a frame on both sides', () => {
  expect(fit(padded)).toEqual({ start: -25, span: 135 })
  expect(fitTo({ start: 20, end: 40 }, 1, clip)).toEqual({ start: 19, span: 22 })
  expect(fitTo({ start: 0, end: 10 }, 1, clip)).toEqual({ start: 0, span: 12 })
})

test.for([
  [0, 0.85],
  [150, 0.85],
  [299, 0.8],
  [150, 1.25],
] as const)('zoom keeps the time under the pointer: at %d by %d', ([at, factor]) => {
  const view = { start: 100, span: 100 }
  const x = axisOf(view, 1000).toX(at)
  const next = zoomAt(view, at, factor, clip)
  expect(next.span).toBeCloseTo(100 * factor)
  // Outside of what is seen it can't stay where it is when the view is at the end of everything
  if (at > 100 && at < 200) expect(axisOf(next, 1000).toX(at)).toBeCloseTo(x)
})

test('zoom from a view that shows everything, and near the end, where C# loses the place', () => {
  const near = zoomAt(fit(clip), 290, 0.8, clip)
  expect(axisOf(near, 1000).toX(290)).toBeCloseTo(axisOf(fit(clip), 1000).toX(290))
  const closest = { start: 100, span: 5 }
  expect(zoomAt(closest, 102, 0.8, clip)).toEqual(closest)
})

test('pan stops at the ends', () => {
  expect(pan({ start: 100, span: 100 }, 30, clip)).toEqual({ start: 130, span: 100 })
  expect(pan({ start: 100, span: 100 }, 900, clip)).toEqual({ start: 200, span: 100 })
})

test.for([
  ['more after the end', { start: 100, span: 100 }, { start: 0, end: 900 }, { start: 100, span: 100 }],
  ['less before the start', { start: -25, span: 60 }, { start: -10, end: 110 }, { start: -25, span: 60 }],
  ['most of it gone', { start: 200, span: 100 }, { start: 0, end: 220 }, { start: 120, span: 100 }],
  ['less than the view', { start: 0, span: 100 }, { start: 0, end: 50 }, { start: 0, span: 50 }],
] as const)('a new extent leaves the picture where it is: %s', ([, view, extent, expected]) => {
  expect(stay(view, extent)).toEqual(expected)
})

test('following goes on by pages, with the playhead at the left edge', () => {
  const view = { start: 100, span: 50 }
  expect(follow(view, 100, clip)).toBe(view)
  expect(follow(view, 150, clip)).toBe(view)
  expect(follow(view, 150.5, clip)).toEqual({ start: 150.5, span: 50 })
  // After a loop
  expect(follow(view, 0, clip)).toEqual({ start: 0, span: 50 })
  expect(follow(view, 290, clip)).toEqual({ start: 250, span: 50 })
})

test.for([
  ['seen already', { start: 110, end: 120 }, 100],
  ['a little to the right', { start: 160, end: 170 }, 120],
  ['a little to the left', { start: 90, end: 95 }, 90],
  ['far away: in the middle', { start: 200, end: 210 }, 180],
  ['longer than the view: its start', { start: 120, end: 290 }, 120],
] as const)('reveal: %s', ([, what, start]) => {
  expect(reveal({ start: 100, span: 50 }, what, clip)).toEqual({ start, span: 50 })
})

const timeAct = [1, 5, 10, 30, 60, 150, 300, 600]
test.for([
  // Pixels of a frame, and what GetLabelInterval gives for 48 pixels
  [1, 60],
  [1.6, 30],
  [3.2, 30],
  [5, 10],
  [9.6, 5],
  [47, 5],
  [48, 1],
  [80, 1],
  [0.16, 300],
  [0.1, 600],
] as const)('labels as in the Time Act Editor: %d pixels a frame', ([wide, step]) => {
  expect(tickStep(axisOf({ start: 0, span: 1000 / wide }, 1000), timeAct, 48)).toBe(step)
})

const animation = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600]
test.for([
  // Frames in 1000 pixels, and what TickStep gives for 40 pixels
  [5, 1],
  [25, 1],
  [26, 2],
  [50, 2],
  [51, 5],
  [250, 10],
  [300, 15],
  [1500, 60],
  [15000, 600],
] as const)('labels as in the Animation Editor: %d frames', ([span, step]) => {
  expect(tickStep(axisOf({ start: 0, span }, 1000), animation, 40)).toBe(step)
})

test('labels go on beyond the last step, where C# lets them run into each other', () => {
  expect(tickStep(axisOf({ start: 0, span: 30_000 }, 1000), animation, 40)).toBe(1200)
})

test('ticks are multiples of the step, also below 0', () => {
  const at = (start: number, span: number, extent: Span) => ticks(axisOf({ start, span }, 100), 5, extent)
  expect(at(-12, 20, padded)).toEqual([-10, -5, 0, 5])
  expect(at(-12, 20, padded).map(String)).toContain('0')
  // Not beyond what there is
  expect(at(100, 40, padded)).toEqual([100, 105, 110])
  expect(at(200, 40, padded)).toEqual([])
})

test.for([
  [0.5, 0],
  [1.5, 2],
  [2.5, 2],
  [-0.5, 0],
  [-1.5, -2],
  [-2.5, -2],
  [2.4999, 2],
  [2.5001, 3],
  [-0.2, 0],
] as const)('rounds as MathF.Round: %d', ([value, expected]) => {
  expect(roundEven(value)).toBe(expected)
})

test('a group stops as one at both ends', () => {
  const group = { start: 10, end: 250 }
  expect(clampGroup(3, group, clip)).toBe(3)
  expect(clampGroup(-30, group, clip)).toBe(-10)
  expect(clampGroup(80, group, clip)).toBe(50)
  // An event that begins before the first frame that is shown
  expect(clampGroup(-3, { start: -4, end: 10 }, clip)).toBe(0)
  expect(clampGroup(3, { start: -4, end: 10 }, clip)).toBe(3)
  expect(clampGroup(5000, group, { start: 0, end: Infinity })).toBe(5000)
})

test('scaling about the playhead', () => {
  // The pointer goes from twenty to forty frames after it
  expect(scaleFactor(100, 120, 140)).toBe(2)
  expect(scaleFactor(100, 80, 90)).toBe(0.5)
  // Never mirrored
  expect(scaleFactor(100, 120, 60)).toBe(0)
  expect(scaled(110, 100, 1.5, clip)).toBe(115)
  expect(scaled(95, 100, 1.5, clip)).toBe(92)
  expect(scaled(105, 100, 0.5, clip)).toBe(102)
  expect(scaled(250, 100, 2, clip)).toBe(300)
})

test('lanes as LayoutEvents: first fit, at least a frame, for ever without an end', () => {
  const lanes = (...items: [number, number | null][]) =>
    packLanes(
      items.map(([start, end]) => ({ start, end })),
      0.03,
      1,
    )
  expect(lanes([0, 10], [5, 8], [8, 9], [10, 12])).toEqual([0, 1, 1, 0])
  // An event of no length still takes a frame
  expect(lanes([0, 0], [0.5, 1], [1, 2])).toEqual([0, 1, 0])
  expect(lanes([0, 10.02], [10, 12])).toEqual([0, 0])
  expect(lanes([0, null], [900, 901])).toEqual([0, 1])
})
