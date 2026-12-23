/** What was asked of Rust, when its items come late: `resource` fetches one request at a time, so often only for the last question. */
import { expect, test, vi } from 'vitest'
import { bar, GREEN, mark, promised, RED, rows, stage, stopClock } from './stage'

type It = Awaited<ReturnType<typeof stage>>
const middles = (it: It) => it.drawn(RED).map(([from, to]) => (from + to) / 2)
const flush = async () => {
  for (let at = 0; at < 5; at++) await Promise.resolve()
}

test('a drag goes on when the items for its press come together with those for the click before', async () => {
  stopClock()
  const oncommit = vi.fn(() => new Promise(() => {}))
  const both = (x: boolean, y: boolean) => [
    bar('x', 0, 10, 20, { selected: x }),
    bar('y', 1, 10, 20, { selected: y, color: GREEN }),
  ]
  const it = await stage({ bars: both(false, false), onpick: () => Promise.resolve(), oncommit })
  await it.user.click(15, 1)
  await it.user.take([15, 0], [18, 0])
  await flush()
  // Rust has done both by the time the items are fetched
  it.set({ bars: both(true, false) })
  expect(it.drawn(RED)).toEqual([[13, 23]])
  await it.user.move(20, 0)
  await it.user.release()
  expect(oncommit).toHaveBeenCalledExactlyOnceWith({ kind: 'move', id: 'x', by: 5, copy: false }, 'one')
})

test('a second drag of the same key goes on when the items for the first one come', async () => {
  stopClock()
  const oncommit = vi.fn(() => Promise.resolve())
  const key = (at: number, selected: boolean) => mark(`0/${at}`, 0, at, { selected })
  const it = await stage({ marks: [key(10, false)], onpick: () => Promise.resolve(), oncommit })
  await it.user.drag([10, 0], [15, 0])
  await it.user.take([15, 0], [20, 0])
  await flush()
  it.set({ marks: [key(15, true)] })
  expect(middles(it)).toEqual([20])
  await it.user.release()
  expect(oncommit).toHaveBeenCalledTimes(2)
})

test('after a quick drag of a key that was not selected, the arrows move it', async () => {
  stopClock()
  const [oncommit, step] = [vi.fn(() => Promise.resolve()), vi.fn()]
  const key = (at: number, selected: boolean) => mark(`0/${at}`, 0, at, { selected })
  let primary: string | undefined
  const it = await stage({
    marks: [key(10, false)],
    onpick: () => Promise.resolve(),
    oncommit,
    nudge: () => primary,
    actions: { step },
  })
  await it.user.drag([10, 0], [15, 0])
  await flush()
  primary = '0/15'
  it.set({ marks: [key(15, true)] })
  await flush()
  await it.user.keys('{ArrowRight}')
  expect(step).not.toHaveBeenCalled()
  expect(oncommit).toHaveBeenCalledTimes(2)
})

test('Ctrl twice on the same bar: it is shown as Rust has it', async () => {
  stopClock()
  const x = (selected: boolean) => [bar('x', 0, 10, 20, { selected })]
  const it = await stage({ bars: x(false), onpick: () => Promise.resolve() })
  await it.user.hold('Control')
  await it.user.click(15, 0)
  await it.user.click(15, 0)
  await it.user.letGo('Control')
  await flush()
  it.set({ bars: x(false) })
  expect(it.colorAt(100, 0)).toBe(RED)
})

test('Right and Left at once: the key is where it was', async () => {
  stopClock()
  const x = () => [bar('x', 0, 10, 20, { selected: true })]
  const it = await stage({ bars: x(), oncommit: () => Promise.resolve(), nudge: () => 'x' })
  it.handle().focus()
  await it.user.keys('{Shift>}{ArrowRight}{ArrowLeft}{/Shift}')
  await flush()
  expect(it.drawn(RED)).toEqual([[10, 20]])
  it.set({ bars: x() })
  expect(it.drawn(RED)).toEqual([[10, 20]])
})

/** The names of the rows whose bar from 10 to 20 is shown as selected, whatever number they have. */
const selected = (it: It) =>
  [...it.root.querySelectorAll('.name')]
    .filter((_, row) => it.colorAt(115, row) === RED && it.colorAt(100, row) !== RED)
    .map((name) => name.textContent.trim())

test('a box over a row that has moved meanwhile shows the same bar as selected after the release', async () => {
  stopClock()
  const onpick = vi.fn(() => Promise.resolve())
  const bars = (shift: number, selected?: string) =>
    ['a', 'b', 'c'].map((id, row) => bar(id, row + shift, 10, 20, { selected: id === selected }))
  const it = await stage({ rows: rows('a', 'b', 'c'), bars: bars(0), onpick })
  await it.user.take([5, 1], [15, 1])
  expect(selected(it)).toEqual(['Row b'])
  // A row more above
  it.set({ rows: rows('new', 'a', 'b', 'c'), bars: bars(1) })
  expect(selected(it)).toEqual(['Row b'])
  await it.user.release()
  expect(onpick).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ rows: [2, 2] }), 'one')
  expect.soft(selected(it), 'after the release').toEqual(['Row b'])
  await flush()
  it.set({ bars: bars(1, 'b') })
  expect.soft(selected(it), 'when Rust has it').toEqual(['Row b'])
})

test('the same for a box while a drop waits, as in the Time Act Editor', async () => {
  stopClock()
  const dropped = promised()
  const onpick = vi.fn(() => Promise.resolve())
  const it = await stage({
    rows: rows('a/0', 'b/0', 'c/0'),
    bars: [bar('x', 0, 10, 20, { selected: true }), bar('y', 0, 30, 40), bar('b', 1, 10, 20), bar('c', 2, 10, 20)],
    ondrag: () => {},
    oncommit: () => dropped.promise,
    onpick,
  })
  await it.user.drag([12, 0], [32, 0])
  await it.user.drag([5, 2], [15, 2])
  expect(onpick).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ rows: [2, 2] }), 'one')
  expect(selected(it)).toEqual(['Row c/0'])
  dropped.resolve()
  await flush()
  const after = (selected: boolean) => ({
    rows: rows('a/0', 'a/1', 'b/0', 'c/0'),
    bars: [
      bar('x', 1, 30, 40, { selected: !selected }),
      bar('y', 0, 30, 40),
      bar('b', 2, 10, 20),
      bar('c', 3, 10, 20, { selected }),
    ],
  })
  it.set(after(false))
  expect.soft(selected(it), 'when the drop has come').toEqual(['Row c/0'])
  await flush()
  it.set(after(true))
  expect.soft(selected(it), 'when Rust has all of it').toEqual(['Row c/0'])
})
