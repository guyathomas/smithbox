import { expect, onTestFinished, test, vi } from 'vitest'
import { tick } from 'svelte'
import { clampGroup, type Before, type Drag } from '..'
import { bar, BLUE, GREEN, mark, promised, RED, refused, rows, shell, soon, stage, stopClock, unhandled } from './stage'

const move = (id: string | number, by: number, copy = false) => ({ kind: 'move', id, by, copy })

test('an item can be dragged at the first press, before Rust has selected it', async () => {
  const said: unknown[] = []
  const answer = promised()
  const { user, drawn } = await stage({
    bars: [bar('x', 0, 10, 20), bar('y', 1, 10, 20, { color: GREEN, selected: true })],
    onpick: (pick, target) => {
      said.push(pick, target)
      return answer.promise
    },
    oncommit: (drag, target) => {
      said.push(drag, target)
      return answer.promise
    },
  })
  await user.take([15, 0], [18, 0])
  expect(said).toEqual([{ kind: 'only', id: 'x' }, 'one'])
  // What was selected before doesn't come along
  expect([drawn(RED), drawn(GREEN, 1)]).toEqual([[[13, 23]], [[10, 20]]])
  await user.release()
  expect(said.slice(2)).toEqual([move('x', 3), 'one'])
  expect(drawn(RED)).toEqual([[13, 23]])
  answer.resolve()
})

test('all that is selected is moved by one of them, and by a click only that one stays', async () => {
  const [onpick, oncommit, onclick] = [vi.fn(), vi.fn(() => new Promise(() => {})), vi.fn()]
  const { user, drawn } = await stage({
    bars: [bar('x', 0, 10, 20, { selected: true }), bar('y', 1, 40, 50, { selected: true })],
    onpick,
    oncommit,
    onclick,
  })
  await user.take([15, 0], [20, 0])
  expect([drawn(RED, 0), drawn(RED, 1)]).toEqual([[[15, 25]], [[45, 55]]])
  await user.release()
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(move('x', 5), 'one')
  expect([onpick, onclick].map((called) => called.mock.calls)).toEqual([[], []])
  await user.click(50, 1)
  expect(onpick).toHaveBeenCalledExactlyOnceWith({ kind: 'only', id: 'y' }, 'one')
  expect(onclick).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ on: 'bar', row: 1 }))
  expect(oncommit).toHaveBeenCalledTimes(1)
})

for (const order of ['the answer first', 'the items first'] as const) {
  test(`a dropped bar doesn’t jump: ${order}`, async () => {
    stopClock()
    const answer = promised()
    const before = [bar('x', 0, 10, 20, { selected: true })]
    const after = [bar('x', 0, 15, 25, { selected: true })]
    const it = await stage({ bars: before, oncommit: () => answer.promise })
    const steps = [
      async () => {
        answer.resolve()
        await answer.promise
        await Promise.resolve()
      },
      () => it.set({ bars: after }),
    ]
    await it.user.drag([12, 0], [17, 0])
    expect(it.drawn(RED)).toEqual([[15, 25]])
    for (const step of order === 'the answer first' ? steps : steps.reverse()) {
      await step()
      expect(it.drawn(RED)).toEqual([[15, 25]])
    }
    // Nothing of the edit is left to act on what comes later
    it.set({ bars: before })
    expect(it.drawn(RED)).toEqual([[10, 20]])
  })
}

test('newer items that have nothing to do with it don’t take a dropped bar back', async () => {
  stopClock()
  const answer = promised()
  const it = await stage({ bars: [bar('x', 0, 10, 20, { selected: true })], oncommit: () => answer.promise })
  await it.user.drag([12, 0], [17, 0])
  answer.resolve()
  await answer.promise
  it.set({ bars: [bar('x', 0, 10, 20, { selected: true }), bar('y', 1, 0, 5)] })
  expect(it.drawn(RED)).toEqual([[15, 25]])
  it.set({ bars: [bar('x', 0, 15, 25, { selected: true }), bar('y', 1, 0, 5)] })
  expect(it.drawn(RED)).toEqual([[15, 25]])
})

test('a second drag before the first one is there adds to it', async () => {
  stopClock()
  const answers = [promised(), promised()]
  let sent = 0
  const it = await stage({
    bars: [bar('x', 0, 10, 20, { selected: true })],
    oncommit: () => answers[sent++]!.promise,
  })
  await it.user.drag([12, 0], [17, 0])
  await it.user.drag([17, 0], [27, 0])
  expect(it.drawn(RED)).toEqual([[25, 35]])
  answers[0]!.resolve()
  await answers[0]!.promise
  it.set({ bars: [bar('x', 0, 15, 25, { selected: true })] })
  expect(it.drawn(RED)).toEqual([[25, 35]])
  answers[1]!.resolve()
  await answers[1]!.promise
  it.set({ bars: [bar('x', 0, 25, 35, { selected: true })] })
  expect(it.drawn(RED)).toEqual([[25, 35]])
})

test('an edit that changed nothing lets go of the bar in the end', async () => {
  stopClock()
  const it = await stage({ bars: [bar('x', 0, 10, 20, { selected: true })], oncommit: () => Promise.resolve() })
  await it.user.drag([12, 0], [17, 0])
  expect(it.drawn(RED)).toEqual([[15, 25]])
  await vi.advanceTimersByTimeAsync(300)
  expect(it.drawn(RED)).toEqual([[10, 20]])
})

test('a refused edit goes back at once and is told', async () => {
  stopClock()
  const seen = unhandled()
  const answer = promised()
  const it = await stage({ bars: [bar('x', 0, 10, 20, { selected: true })], oncommit: () => answer.promise })
  await it.user.drag([12, 0], [17, 0])
  answer.reject(refused())
  await expect.poll(() => seen.mock.calls).toEqual([['refused']])
  expect(it.drawn(RED)).toEqual([[10, 20]])
})

test('an editor without Rust may change the items at once', async () => {
  const it = await stage({ bars: [bar('x', 0, 10, 20, { selected: true })] })
  it.set({ oncommit: () => it.set({ bars: [bar('x', 0, 15, 25, { selected: true })] }) })
  await it.user.drag([12, 0], [17, 0])
  expect(it.drawn(RED)).toEqual([[15, 25]])
  it.set({ bars: [bar('x', 0, 40, 50, { selected: true })] })
  expect(it.drawn(RED)).toEqual([[40, 50]])
})

test('with ondrag the bars move as Rust moves them, and only then', async () => {
  const [ondrag, oncommit, oncancel] = [vi.fn(), vi.fn(), vi.fn()]
  const it = await stage({ bars: [bar('x', 0, 10, 20, { selected: true })], ondrag, oncommit, oncancel })
  await it.user.take([12, 0], [15, 0])
  expect(ondrag.mock.calls).toEqual([[move('x', 3), 'one']])
  expect(it.drawn(RED)).toEqual([[10, 20]])
  it.set({ bars: [bar('x', 0, 13, 23, { selected: true })] })
  expect(it.drawn(RED)).toEqual([[13, 23]])
  // The bar under the pointer has moved, and the distance still counts from the press
  await it.user.move(17, 0)
  expect(ondrag).toHaveBeenLastCalledWith(move('x', 5), 'one')
  await it.user.release()
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(move('x', 5), 'one')
  expect(oncancel).not.toHaveBeenCalled()
  it.set({ bars: [bar('x', 0, 15, 25, { selected: true })] })
  expect(it.drawn(RED)).toEqual([[15, 25]])
})

test('no row jumps under a drag, and the new rows are there when the dropped bar is', async () => {
  stopClock()
  const answer = promised()
  const it = await stage({
    rows: rows('a/0', 'b/0'),
    bars: [
      bar('x', 0, 10, 20, { selected: true }),
      bar('y', 0, 30, 40, { color: GREEN }),
      bar('z', 1, 0, 5, { color: BLUE }),
    ],
    ondrag: () => {},
    oncommit: () => answer.promise,
  })
  await it.user.take([12, 0], [32, 0])
  // Both are at the same time now, so Rust packs them into two lanes
  const packed = {
    rows: rows('a/0', 'a/1', 'b/0'),
    bars: [
      bar('x', 1, 30, 40, { selected: true }),
      bar('y', 0, 30, 40, { color: GREEN }),
      bar('z', 2, 0, 5, { color: BLUE }),
    ],
  }
  it.set(packed)
  expect(it.drawn(BLUE, 1)).toEqual([[0, 5]])
  await it.user.release()
  expect(it.drawn(BLUE, 1)).toEqual([[0, 5]])
  answer.resolve()
  await answer.promise
  it.set({ bars: [...packed.bars] })
  expect([it.drawn(RED, 1), it.drawn(BLUE, 1), it.drawn(BLUE, 2)]).toEqual([[[30, 40]], [], [[0, 5]]])
})

test('a press while a dropped bar waits meets the row that is seen', async () => {
  const onpick = vi.fn()
  const it = await stage({
    rows: rows('a/0', 'b/0', 'c/0'),
    bars: [bar('x', 0, 10, 20, { selected: true }), bar('y', 0, 30, 40)],
    ondrag: () => {},
    oncommit: () => new Promise(() => {}),
    onpick,
  })
  await it.user.take([12, 0], [32, 0])
  it.set({
    rows: rows('a/0', 'a/1', 'b/0', 'c/0'),
    bars: [bar('x', 1, 30, 40, { selected: true }), bar('y', 0, 30, 40)],
  })
  await it.user.release()
  await it.user.drag([60, 2], [70, 2])
  expect(onpick).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ rows: [3, 3] }), 'one')
  // That row is gone meanwhile
  it.set({ rows: rows('a/0', 'a/1', 'b/0') })
  await it.user.drag([60, 2], [70, 2])
  expect(onpick).toHaveBeenLastCalledWith({ kind: 'none' }, 'one')
})

test('no row jumps between Escape and the answer to it', async () => {
  stopClock()
  const answer = promised()
  const before = {
    rows: rows('a/0', 'b/0'),
    bars: [bar('x', 0, 10, 20, { selected: true }), bar('y', 0, 30, 40), bar('z', 1, 0, 5, { color: BLUE })],
  }
  const it = await stage({ ...before, ondrag: () => {}, oncommit: () => {}, oncancel: () => answer.promise })
  await it.user.take([12, 0], [32, 0])
  it.set({
    rows: rows('a/0', 'a/1', 'b/0'),
    bars: [bar('x', 1, 30, 40, { selected: true }), bar('y', 0, 30, 40), bar('z', 2, 0, 5, { color: BLUE })],
  })
  await it.user.keys('{Escape}')
  expect(it.drawn(BLUE, 1)).toEqual([[0, 5]])
  answer.resolve()
  await answer.promise
  expect(it.drawn(BLUE, 1)).toEqual([[0, 5]])
  it.set({ ...before, bars: [...before.bars] })
  expect([it.drawn(RED), it.drawn(BLUE, 1)]).toEqual([
    [
      [10, 20],
      [30, 40],
    ],
    [[0, 5]],
  ])
  // Nothing is held any more: a new row is there at once
  it.set({ rows: rows('new', 'a/0', 'b/0'), bars: [bar('z', 2, 0, 5, { color: BLUE })] })
  expect(it.drawn(BLUE, 2)).toEqual([[0, 5]])
})

test('the ends of all that is selected, also when taken from outside', async () => {
  const oncommit = vi.fn(() => new Promise(() => {}))
  const it = await stage({
    bars: [bar('x', 0, 10, 20, { selected: true }), bar('y', 1, 40, 42, { selected: true })],
    oncommit,
  })
  await it.user.drag([20, 0, { x: 4 }], [17, 0, { x: 4 }])
  expect(oncommit).toHaveBeenLastCalledWith({ kind: 'end', id: 'x', by: -3 }, 'one')
  expect([it.drawn(RED, 0), it.drawn(RED, 1)]).toEqual([[[10, 17]], [[40, 41]]])
  await it.user.drag([10, 0], [8, 0])
  expect(oncommit).toHaveBeenLastCalledWith({ kind: 'start', id: 'x', by: -2 }, 'one')
  expect([it.drawn(RED, 0), it.drawn(RED, 1)]).toEqual([[[8, 17]], [[38, 41]]])
})

test('modifiers change a drag that stands still, and what is shown is what is done', async () => {
  const oncommit = vi.fn(() => new Promise(() => {}))
  const it = await stage({
    marks: [mark('x', 0, 60, { selected: true }), mark('y', 1, 70, { selected: true })],
    playhead: 50,
    oncommit,
    gesture: ({ alt, shift }) => ({ kind: shift ? 'scale' : undefined, copy: alt }),
    readout: (drag) => JSON.stringify(drag),
  })
  const at = (row: number) => it.drawn(RED, row).map(([from, to]) => (from + to) / 2)
  await it.user.take([60, 0], [65, 0])
  expect([at(0), at(1)]).toEqual([[65], [75]])
  await it.user.hold('Shift')
  expect([at(0), at(1)]).toEqual([[65], [80]])
  await it.user.hold('Alt')
  const drag = { kind: 'scale', id: 'x', pivot: 50, factor: 1.5, copy: true }
  expect(JSON.parse(document.querySelector('.hint')!.textContent)).toEqual(drag)
  await it.user.letGo('Alt')
  await it.user.letGo('Shift')
  expect([at(0), at(1)]).toEqual([[65], [75]])
  await it.user.hold('Alt')
  await it.user.release()
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(move('x', 5, true), 'one')
  expect(document.querySelector('.hint')).toBeNull()
})

const breaks: Record<string, (it: Awaited<ReturnType<typeof stage>>) => unknown> = {
  Escape: (it) => it.user.keys('{Escape}'),
  'a window that loses the focus': () => dispatchEvent(new Event('blur')),
  'a pointer that is lost': (it) =>
    it.find('.frame').dispatchEvent(new PointerEvent('pointercancel', { pointerId: 1, bubbles: true })),
  'another target': (it) => it.set({ target: 'two', bars: [bar('x', 0, 50, 60, { selected: true })] }),
  'another view': (it) => it.set({ viewKey: 'other' }),
  'a deleted item': (it) => it.set({ bars: [bar('y', 1, 10, 20)] }),
  'the editor': (it) => it.handle().cancel(),
  'its end': (it) => it.remove(),
}
for (const [what, breaks_] of Object.entries(breaks)) {
  test(`a drag is broken off by ${what}: nothing is sent, not at the release either`, async () => {
    const called = { ondrag: vi.fn(), oncommit: vi.fn(), oncancel: vi.fn(), onpick: vi.fn(), onclick: vi.fn() }
    const it = await stage({ bars: [bar('x', 0, 10, 20, { selected: true })], ...called })
    const reached = shell()
    await it.user.take([12, 0], [17, 0])
    await breaks_(it)
    expect(called.oncancel).toHaveBeenCalledOnce()
    await it.user.move(30, 0)
    await it.user.release()
    expect(called.ondrag).toHaveBeenCalledOnce()
    for (const never of [called.oncommit, called.onpick, called.onclick]) expect(never).not.toHaveBeenCalled()
    expect(called.oncancel).toHaveBeenCalledOnce()
    expect(reached).toEqual([])
  })
}

test('an edit goes to what was shown at the press', async () => {
  const oncommit = vi.fn()
  const target = { clip: 1 }
  const it = await stage({ bars: [bar('x', 0, 10, 20, { selected: true })], target: target as never, oncommit })
  await it.user.take([12, 0], [17, 0])
  // Only another object with the same in it
  it.set({ target: { clip: 1 } as never })
  target.clip = 2
  await it.user.release()
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(move('x', 5), { clip: 1 })
})

test('of an edit before nothing is left on another target', async () => {
  const it = await stage({
    bars: [bar('x', 0, 10, 20)],
    onpick: () => new Promise(() => {}),
    oncommit: () => new Promise(() => {}),
  })
  await it.user.drag([12, 0], [17, 0])
  it.set({ target: 'two' })
  expect(it.drawn(RED)).toEqual([[10, 20]])
})

test('a drag back to where it began takes back what was shown, and is no edit', async () => {
  const called = { ondrag: vi.fn(), oncommit: vi.fn(), oncancel: vi.fn(), onclick: vi.fn(), onpick: vi.fn() }
  const { user } = await stage({ bars: [bar('x', 0, 10, 20, { selected: true })], ...called })
  await user.drag([12, 0], [17, 0], [12, 0])
  expect(called.oncancel).toHaveBeenCalledOnce()
  for (const never of [called.oncommit, called.onclick, called.onpick]) expect(never).not.toHaveBeenCalled()
})

test('a field that is left has sent its text before the press acts', async () => {
  const said: unknown[] = []
  const it = await stage(
    { bars: [bar('x', 0, 10, 20)], onpick: (pick) => said.push(pick), oncommit: (drag) => said.push(drag) },
    (text) => said.push(text),
  )
  const field = it.find<HTMLInputElement>('input')
  field.focus()
  await it.user.keys('typed')
  await it.user.drag([12, 0], [17, 0])
  expect(said).toEqual(['typed', { kind: 'only', id: 'x' }, move('x', 5)])
  expect(document.activeElement).toBe(it.root)
})

test('held at the edge it goes on, as far as there is something', async () => {
  const oncommit = vi.fn()
  const it = await stage({
    bars: [bar('x', 0, 10, 20, { selected: true })],
    frameWidth: 50 / 14,
    oncommit,
    limit: (drag) => (drag.kind === 'move' ? { ...drag, by: Math.min(drag.by, 80) } : drag),
  })
  // The pan is capped per animation frame, so exercise the full journey even on a busy browser.
  vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame'] })
  onTestFinished(() => void vi.useRealTimers())
  const advance = async (frames: number) => {
    for (let i = 0; i < frames; i++) vi.advanceTimersToNextFrame()
    await tick()
  }
  // 50 pixels a frame, and the track shows the first 20 of them. To its very edge
  await it.user.take([75, 0], [99.9, 0])
  await advance(10)
  expect(it.drawn(RED)).not.toEqual([[50, 100]])
  // The view has 4000 pixels to travel, at about 13 pixels per animation frame here.
  await advance(320)
  expect(it.drawn(RED)).toEqual([[50, 100]])
  expect(oncommit).not.toHaveBeenCalled()
  await it.user.release()
  expect(vi.getTimerCount()).toBe(0)
  const released = it.drawn(RED)
  await advance(10)
  expect(it.drawn(RED)).toEqual(released)
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(move('x', 80), 'one')
})

test('other buttons do nothing during a drag', async () => {
  const [oncommit, menu] = [vi.fn(), vi.fn(() => [])]
  const { user } = await stage({ bars: [bar('x', 0, 10, 20, { selected: true })], oncommit, menu })
  await user.take([12, 0], [17, 0])
  await user.press('right')
  await user.move(18, 0)
  await user.release('right')
  expect(oncommit).not.toHaveBeenCalled()
  await user.move(19, 0)
  await user.release()
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(move('x', 7), 'one')
  expect(menu).not.toHaveBeenCalled()
})

test('a release that nobody saw ends it', async () => {
  const [oncommit, oncancel] = [vi.fn(), vi.fn()]
  const it = await stage({ bars: [bar('x', 0, 10, 20, { selected: true })], ondrag: () => {}, oncommit, oncancel })
  await it.user.take([12, 0], [17, 0])
  it.find('.frame').dispatchEvent(new PointerEvent('pointermove', { pointerId: 1, buttons: 0, bubbles: true }))
  expect(oncancel).toHaveBeenCalledOnce()
  await it.user.release()
  expect(oncommit).not.toHaveBeenCalled()
})

test('a held arrow key is one edit, at its release', async () => {
  const [oncommit, step] = [vi.fn(() => new Promise(() => {})), vi.fn()]
  const it = await stage({
    marks: [mark('x', 0, 20, { selected: true })],
    oncommit,
    actions: { step },
    nudge: ({ ctrl, alt }) => (ctrl || alt ? undefined : 'x'),
  })
  it.handle().focus()
  const at = () => it.drawn(RED).map(([from, to]) => (from + to) / 2)
  await it.user.keys('{ArrowRight>3}')
  expect(at()).toEqual([23])
  expect(oncommit).not.toHaveBeenCalled()
  await it.user.keys('{/ArrowRight}')
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(move('x', 3), 'one')
  await it.user.keys('{Shift>}{ArrowRight}{/Shift}')
  expect(oncommit).toHaveBeenLastCalledWith(move('x', 10), 'one')
  expect(at()).toEqual([33])
  // Broken off while it is down
  await it.user.keys('{ArrowLeft>2}{Escape}{/ArrowLeft}')
  expect(at()).toEqual([33])
  expect(oncommit).toHaveBeenCalledTimes(2)
  // What was done before the keyboard goes elsewhere is done
  await it.user.keys('{ArrowLeft>2}')
  it.root.blur()
  await it.user.keys('{/ArrowLeft}')
  expect(oncommit).toHaveBeenCalledTimes(3)
  expect(oncommit).toHaveBeenLastCalledWith(move('x', -2), 'one')
  expect(at()).toEqual([31])
  expect(step).not.toHaveBeenCalled()
})

test('a held arrow key ends with the next key, which acts after it', async () => {
  const said: unknown[] = []
  const it = await stage({
    marks: [mark('x', 0, 20, { selected: true })],
    oncommit: (drag) => void said.push(drag),
    actions: { play: () => said.push('play') },
    nudge: () => 'x',
  })
  const shortcut = ({ key }: KeyboardEvent) => void (key === 'Delete' && said.push('delete'))
  addEventListener('keydown', shortcut)
  onTestFinished(() => removeEventListener('keydown', shortcut))
  it.handle().focus()
  await it.user.keys('{ArrowRight>}{Delete}{/ArrowRight}')
  expect(said).toEqual([move('x', 1), 'delete'])
  await it.user.keys('{ArrowRight>}[Space]{/ArrowRight}')
  expect(said.slice(2)).toEqual([move('x', 1), 'play'])
  // Shift is no key of its own
  await it.user.keys('{ArrowRight>}{Shift>}{/Shift}')
  expect(said).toHaveLength(4)
  await it.user.keys('{/ArrowRight}')
  expect(said).toHaveLength(5)
})

test('a press while an arrow is still down isn’t lost: it acts on what the arrow has done, as the next key does', async () => {
  const said: unknown[] = []
  const it = await stage({
    bars: [bar('x', 0, 10, 20, { selected: true }), bar('y', 1, 40, 50)],
    oncommit: (drag) => (said.push([drag.kind, drag.id]), new Promise(() => {})),
    onpick: (pick) => (said.push([pick.kind, 'id' in pick && pick.id]), new Promise(() => {})),
    nudge: () => 'x',
  })
  it.handle().focus()
  await it.user.keys('{ArrowRight>}')
  await it.user.move(45, 1)
  await it.user.press()
  // It comes up a moment later
  await it.user.keys('{/ArrowRight}')
  await it.user.release()
  expect(said).toEqual([
    ['move', 'x'],
    ['only', 'y'],
  ])
})

test('another target doesn’t take back what a held arrow key has done', async () => {
  const oncommit = vi.fn()
  const it = await stage({ marks: [mark('x', 0, 20, { selected: true })], oncommit, nudge: () => 'x' })
  it.handle().focus()
  await it.user.keys('{ArrowRight>}')
  it.set({ target: 'two' })
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(move('x', 1), 'one')
  await it.user.keys('{/ArrowRight}')
  expect(oncommit).toHaveBeenCalledOnce()
})

test('a range and a pin', async () => {
  const [onrange, onpin, onseek] = [vi.fn(), vi.fn(), vi.fn()]
  const it = await stage({ pins: [{ id: 'end', at: 80, least: 5 }], onrange, onpin, onseek, playhead: 3 })
  await it.user.hold('Shift')
  await it.user.drag([20, -1], [40.3, -1])
  expect(onrange).toHaveBeenCalledExactlyOnceWith({ start: 20, end: 40 })
  await it.user.click(50, -1)
  expect(onrange).toHaveBeenLastCalledWith(undefined)
  await it.user.letGo('Shift')
  expect(onseek).not.toHaveBeenCalled()
  // On its tip, which is left of its time
  await it.user.take([80, -1, { x: -4 }], [70, -1, { x: -4 }])
  expect(it.frameOf('.line:not(.playhead)')).toBe(70)
  await it.user.release()
  expect(onpin).toHaveBeenCalledExactlyOnceWith('end', 70, 'one')
  await it.user.click(80, -1, { x: -4 })
  expect(onpin).toHaveBeenCalledOnce()
  expect(onseek).not.toHaveBeenCalled()
})

test('the playhead is where it was dragged to before the editor has it there', async () => {
  stopClock()
  const onseek = vi.fn()
  const it = await stage({ playhead: 10, onseek })
  await it.user.take([30.2, -1], [40, 2])
  expect(onseek.mock.calls).toEqual([
    [30, false],
    [40, false],
  ])
  it.set({ playhead: 30 })
  expect(it.frameOf('.playhead')).toBe(40)
  await it.user.release()
  expect(onseek).toHaveBeenLastCalledWith(40, true)
  expect(it.frameOf('.playhead')).toBe(40)
  it.set({ playhead: 40 })
  it.set({ playhead: 41 })
  expect(it.frameOf('.playhead')).toBe(41)
  // The editor has put it elsewhere
  await it.user.click(50, -1)
  expect(it.frameOf('.playhead')).toBe(50)
  await vi.advanceTimersByTimeAsync(300)
  expect(it.frameOf('.playhead')).toBe(41)
})

test('a key that is known by its frame doesn’t jump when its id changes with it', async () => {
  stopClock()
  // Two in a row by the distance between them, so that one takes the other's place and id
  const key = (at: number, more = {}) => mark(`0/${at}`, 0, at, { selected: true, ...more })
  const answers = [promised(), promised()]
  let sent = 0
  const it = await stage({ marks: [key(10), key(20)], oncommit: () => answers[sent++]!.promise })
  const at = () => it.drawn(RED).map(([from, to]) => (from + to) / 2)
  await it.user.drag([10, 0], [20, 0])
  expect(at()).toEqual([20, 30])
  // And once more before the first answer
  await it.user.drag([20, 0], [30, 0])
  expect(at()).toEqual([30, 40])
  it.set({ marks: [key(20), key(30)] })
  expect(at()).toEqual([30, 40])
  answers[0]!.resolve()
  await answers[0]!.promise
  expect(at()).toEqual([30, 40])
  it.set({ marks: [key(30), key(40)] })
  expect(at()).toEqual([30, 40])
  answers[1]!.resolve()
  await answers[1]!.promise
  expect(at()).toEqual([30, 40])
})

const middles = (it: Awaited<ReturnType<typeof stage>>, row = 0) =>
  it.drawn(RED, row).map(([from, to]) => (from + to) / 2)

test('keys that are dropped where others are stay there until Rust has answered', async () => {
  stopClock()
  const answer = promised()
  // A baked clip has one on every frame
  const baked = (...selected: number[]) =>
    Array.from({ length: 12 }, (_, index) => {
      const at = index * 5
      return mark(`0/${at}`, 0, at, selected.includes(at) ? { selected: true } : { color: GREEN })
    })
  const it = await stage({ marks: baked(10, 15), oncommit: () => answer.promise })
  await it.user.drag([10, 0], [15, 0])
  expect(middles(it)).toEqual([15, 20])
  answer.resolve()
  await answer.promise
  // Newer ones, but from before the edit
  it.set({ marks: baked(10, 15) })
  expect(middles(it)).toEqual([15, 20])
  it.set({ marks: baked(15, 20).filter(({ at }) => at !== 10) })
  expect(middles(it)).toEqual([15, 20])
  // Nothing of the edit is left
  it.set({ marks: baked(10, 15) })
  expect(middles(it)).toEqual([10, 15])
})

test('of a mark for several keys only some are moved, and the rest stays', async () => {
  stopClock()
  const answer = promised()
  const it = await stage({
    marks: [mark('all/10', 0, 10, { selected: 'some' }), mark('b', 1, 10, { selected: true })],
    oncommit: () => answer.promise,
  })
  const at = () => it.drawn(RED).map(([from, to]) => (from + to) / 2)
  await it.user.drag([10, 1], [15, 1])
  expect(at()).toEqual([10, 15])
  it.set({
    marks: [mark('all/10', 0, 10), mark('all/15', 0, 15, { selected: true }), mark('b', 1, 15, { selected: true })],
  })
  expect(at()).toEqual([10, 15])
  expect(it.drawn(RED, 1)).toHaveLength(1)
})

test('the limits are asked with what was selected at the press', async () => {
  const limit = vi.fn((drag: Drag, { selected }: Before): Drag =>
    drag.kind === 'move' ? { ...drag, by: clampGroup(drag.by, selected, { start: 0, end: 100 }) } : drag,
  )
  const it = await stage({
    // Rust doesn't know yet that only the first is selected now
    bars: [bar('x', 0, 10, 40), bar('y', 1, 80, 95, { selected: true })],
    onpick: () => new Promise(() => {}),
    ondrag: () => {},
    oncommit: () => {},
    limit,
  })
  await it.user.take([15, 0], [18, 0])
  // With `ondrag` the items have moved meanwhile
  it.set({ extent: { start: 0, end: 200 }, bars: [bar('x', 0, 13, 43), bar('y', 1, 80, 95, { selected: true })] })
  await it.user.move(90, 0)
  expect(limit).toHaveBeenLastCalledWith(expect.objectContaining({ by: 75 }), {
    selected: { start: 10, end: 40 },
    extent: { start: 0, end: 100 },
  })
  expect(limit).toHaveLastReturnedWith(expect.objectContaining({ by: 60 }))
})

test('taken by a mark of which only some are selected, all of its keys go along', async () => {
  const picked = vi.fn(() => new Promise(() => {}))
  const it = await stage({
    marks: [mark('all/10', 0, 10, { selected: 'some' })],
    onpick: picked,
    oncommit: () => {},
  })
  await it.user.take([10, 0], [15, 0])
  expect(picked).toHaveBeenCalledExactlyOnceWith({ kind: 'only', id: 'all/10' }, 'one')
  expect(it.drawn(RED).map(([from, to]) => (from + to) / 2)).toEqual([15])
})

// A drag moves what is selected

test('a drag ends when the press on its item was refused', async () => {
  const seen = unhandled()
  const [oncommit, answer] = [vi.fn(), promised()]
  const it = await stage({
    bars: [bar('x', 0, 10, 20), bar('y', 1, 10, 20, { color: GREEN, selected: true })],
    onpick: () => answer.promise,
    oncommit,
  })
  await it.user.take([15, 0], [18, 0])
  answer.reject(refused())
  await expect.poll(() => seen.mock.calls.length).toBe(1)
  await it.user.move(25, 0)
  // And not the other one goes along
  expect([it.drawn(RED), it.drawn(GREEN, 1)]).toEqual([[[10, 20]], [[10, 20]]])
  await it.user.release()
  expect(oncommit).not.toHaveBeenCalled()
})

test('a drag ends when something else gets selected meanwhile', async () => {
  const [oncommit, oncancel] = [vi.fn(), vi.fn()]
  const it = await stage({
    bars: [bar('x', 0, 10, 20, { selected: true }), bar('y', 1, 10, 20)],
    onpick: () => {},
    ondrag: () => {},
    oncommit,
    oncancel,
  })
  await it.user.take([15, 0], [18, 0])
  it.set({ bars: [bar('x', 0, 10, 20), bar('y', 1, 10, 20, { selected: true })] })
  await it.user.move(25, 0)
  await it.user.release()
  expect(oncommit).not.toHaveBeenCalled()
  expect(oncancel).toHaveBeenCalledOnce()
})

test('what was pressed stays under the pointer when its items take long to come', async () => {
  const before = [bar('x', 0, 10, 20), bar('y', 1, 10, 20, { color: GREEN, selected: true })]
  const it = await stage({ bars: before, onpick: () => Promise.resolve(), oncommit: () => new Promise(() => {}) })
  await it.user.take([15, 0], [18, 0])
  await soon(350)
  expect([it.drawn(RED), it.drawn(GREEN, 1)]).toEqual([[[13, 23]], [[10, 20]]])
  // Others that come meanwhile aren't those either
  it.set({ bars: [...before] })
  expect([it.drawn(RED), it.drawn(GREEN, 1)]).toEqual([[[13, 23]], [[10, 20]]])
  await it.user.release()
  await soon()
  expect([it.drawn(RED), it.drawn(GREEN, 1)]).toEqual([[[13, 23]], [[10, 20]]])
  // As long as the edit is waited for, it is also shown as selected
  expect([it.colorAt(130, 0) !== RED, it.colorAt(100, 1) !== GREEN]).toEqual([true, false])
})

test('the second of two quick clicks stays selected when only the first has come', async () => {
  stopClock()
  const answers = [promised(), promised()]
  let sent = 0
  const both = (x: boolean, y: boolean) => [bar('x', 0, 10, 20, { selected: x }), bar('y', 1, 10, 20, { selected: y })]
  const it = await stage({ bars: both(false, false), onpick: () => answers[sent++]!.promise })
  const selected = () => [it.colorAt(100, 0) !== RED, it.colorAt(100, 1) !== RED]
  await it.user.click(15, 0)
  await it.user.click(15, 1)
  for (const answer of answers) {
    answer.resolve()
    await answer.promise
    it.set({ bars: both(true, false) })
    expect(selected()).toEqual([false, true])
  }
  it.set({ bars: both(false, true) })
  // And nothing of it is left
  it.set({ bars: both(true, false) })
  expect(selected()).toEqual([true, false])
})

test('what Rust selects with it is seen as soon as it comes', async () => {
  stopClock()
  const both = (selected: boolean) => [bar('x', 0, 10, 20, { selected }), bar('y', 1, 10, 20, { selected })]
  const it = await stage({ bars: both(false), onpick: () => Promise.resolve() })
  const selected = () => [it.colorAt(100, 0) !== RED, it.colorAt(100, 1) !== RED]
  await it.user.click(15, 0)
  expect(selected()).toEqual([true, false])
  it.set({ bars: both(true) })
  expect(selected()).toEqual([true, true])
})

test('the text beside the pointer is that of the items that have come', async () => {
  const it = await stage({ bars: [bar('x', 0, 10, 20, { selected: true })], ondrag: () => {}, oncommit: () => {} })
  let start = 10
  it.set({ readout: () => `From ${start}` })
  const text = () => document.querySelector('.hint')?.textContent
  await it.user.take([12, 0], [15, 0])
  expect(text()).toBe('From 10')
  start = 13
  it.set({ bars: [bar('x', 0, 13, 23, { selected: true })] })
  expect(text()).toBe('From 13')
  await it.user.release()
  expect(text()).toBeUndefined()
})

test('a copy that came before the answer isn’t made twice', async () => {
  stopClock()
  const answer = promised()
  const it = await stage({
    marks: [mark('x', 0, 10, { selected: true })],
    gesture: () => ({ copy: true }),
    oncommit: () => answer.promise,
  })
  const at = () => it.drawn(RED).map(([from, to]) => (from + to) / 2)
  await it.user.drag([10, 0], [15, 0])
  // The one that stays is pale until then
  expect(at()).toEqual([15])
  it.set({ marks: [mark('x', 0, 10), mark('y', 0, 15, { selected: true })] })
  expect(at()).toEqual([10, 15])
  answer.resolve()
  await answer.promise
  expect(at()).toEqual([10, 15])
})

test('the picture holds still under a drag', async () => {
  const it = await stage({
    bars: [bar('x', 0, 10, 20, { selected: true }), bar('y', 1, 40, 50, { color: GREEN })],
    playing: true,
    playhead: 50,
    ondrag: () => {},
    oncommit: () => {},
  })
  await it.user.take([12, 0], [42, 0])
  // Everything was shown, and now there is more
  it.set({ extent: { start: -100, end: 100 } })
  expect(it.drawn(GREEN, 1)).toEqual([[40, 50]])
  await it.user.release()
  await vi.waitFor(() => expect(it.drawn(GREEN, 1)).toEqual([[70, 75]]))

  it.set({ extent: { start: 0, end: 100 } })
  it.handle().fit({ start: 0, end: 50 })
  it.set({ playhead: 10 })
  await it.user.take([22, 0], [24, 0])
  it.set({ playhead: 60 })
  expect(it.frameOf('.playhead')).toBe(120)
  await it.user.release()
  await vi.waitFor(() => expect(it.frameOf('.playhead')).toBeLessThanOrEqual(100))
})

test('the end of a drag is no click for what is around it', async () => {
  const seen = vi.fn()
  addEventListener('click', seen)
  onTestFinished(() => removeEventListener('click', seen))
  const it = await stage({ bars: [bar('x', 0, 10, 20, { selected: true })], oncommit: () => {} })
  await it.user.drag([12, 0], [17, 0])
  expect(seen).not.toHaveBeenCalled()
  await it.user.click(50, 2)
  expect(seen).toHaveBeenCalledOnce()
})

test('the menu of a right press in a drag doesn’t come after it either', async () => {
  const menu = vi.fn(() => [])
  const it = await stage({ bars: [bar('x', 0, 10, 20, { selected: true })], oncommit: () => {}, menu })
  // On Windows it opens when the button comes up
  const opens = () =>
    it
      .find('.scroller')
      .dispatchEvent(new MouseEvent('contextmenu', { button: 2, clientX: 276, clientY: 34, bubbles: true }))
  await it.user.take([12, 0], [17, 0])
  await it.user.press('right')
  await it.user.release()
  await it.user.release('right')
  opens()
  expect(menu).not.toHaveBeenCalled()
  // From the keyboard it opens
  it.root.dispatchEvent(new MouseEvent('contextmenu', { button: 0, bubbles: true, cancelable: true }))
  expect(menu).toHaveBeenCalledOnce()
  await it.user.move(50, 1)
  await it.user.press('right')
  await it.user.release('right')
  expect(menu).toHaveBeenCalledTimes(2)
})

test('a mistake in an editor doesn’t leave a drag behind', async () => {
  const seen = vi.fn((event: ErrorEvent) => {
    event.preventDefault()
    event.stopImmediatePropagation()
  })
  addEventListener('error', seen, true)
  onTestFinished(() => removeEventListener('error', seen, true))
  const it = await stage({
    bars: [bar('x', 0, 10, 20, { selected: true })],
    oncommit: () => {
      throw new Error('mistake')
    },
  })
  await it.user.drag([12, 0], [17, 0])
  expect(seen).toHaveBeenCalledOnce()
  await it.user.move(40, 0)
  expect(it.drawn(RED)).toEqual([[10, 20]])
  const oncommit = vi.fn()
  it.set({ oncommit })
  await it.user.drag([12, 0], [13, 0])
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(move('x', 1), 'one')
})
