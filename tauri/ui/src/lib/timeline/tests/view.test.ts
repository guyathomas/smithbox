import { expect, onTestFinished, test, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { setLook, setTheme } from '$lib/kit'
import type { Hit, TimelineWindow } from '..'
import { bar, BLUE, GREEN, mark, promised, RED, refused, rows, shell, soon, stage, stopClock, unhandled } from './stage'

const many = (count: number) => rows(...Array.from({ length: count }, (_, at) => String(at)))

test('beside the items: nothing, a box, or more of them', async () => {
  const onpick = vi.fn(() => new Promise(() => {}))
  const it = await stage({
    bars: [bar('x', 0, 10, 20, { selected: true }), bar('y', 1, 30, 40), bar('z', 2, 60, null, { locked: true })],
    onpick,
  })
  const outlined = (row: number, from: number) => {
    // The frame of what is selected is two pixels wide, and the colour begins after it
    return it.colorAt(from * 10, row) !== RED
  }
  expect([outlined(0, 10), outlined(1, 30)]).toEqual([true, false])
  await it.user.take([25, 0], [32, 1])
  // Before the release it is seen what will be selected
  expect([outlined(0, 10), outlined(1, 30)]).toEqual([false, true])
  await it.user.hold('Control')
  expect([outlined(0, 10), outlined(1, 30)]).toEqual([true, true])
  await it.user.release()
  await it.user.letGo('Control')
  expect(onpick).toHaveBeenCalledExactlyOnceWith(
    { kind: 'box', rows: [0, 1], span: { start: 25, end: 32 }, add: true },
    'one',
  )
  expect([outlined(0, 10), outlined(1, 30)]).toEqual([true, true])
  await it.user.click(70, 2)
  expect(onpick).toHaveBeenLastCalledWith({ kind: 'none' }, 'one')
  // Broken off
  await it.user.take([25, 0], [32, 1])
  await it.user.keys('{Escape}')
  await it.user.release()
  expect(onpick).toHaveBeenCalledTimes(2)
  expect([outlined(0, 10), outlined(1, 30)]).toEqual([false, false])
})

test('a box goes on over rows that are further down', async () => {
  const onpick = vi.fn()
  const it = await stage({ rows: many(40), onpick })
  await it.user.take([20, 2], [30, 12.4])
  await expect.poll(() => it.scroller.scrollTop, { timeout: 10_000 }).toBe(40 * 20 - it.scroller.clientHeight)
  await it.user.release()
  expect(onpick).toHaveBeenCalledExactlyOnceWith(
    { kind: 'box', rows: [2, expect.toBeOneOf([38, 39])], span: { start: 20, end: 30 }, add: false },
    'one',
  )
})

test('the wheel scrolls the rows, and with Ctrl it zooms at the pointer', async () => {
  const it = await stage({ rows: many(40), bars: [bar('x', 0, 40, 60), bar('y', 5, 40, 60, { color: GREEN })] })
  await it.user.move(50, 2)
  await it.user.hold('Control')
  await it.user.wheel(-400)
  await expect.poll(() => it.drawn(RED)).toEqual([[26, 74]])
  // Four notches of 1.25 are nearly two and a half times as close, and the middle stays
  expect(it.scroller.scrollTop).toBe(0)
  await it.user.wheel(1000)
  await expect.poll(() => it.drawn(RED)).toEqual([[40, 60]])
  await it.user.letGo('Control')
  await it.user.wheel(100)
  await expect.poll(() => it.scroller.scrollTop).toBe(100)
  await expect.poll(() => it.drawn(GREEN, 0)).toEqual([[40, 60]])
  // On the ruler too, where the browser has nothing to scroll
  await it.user.move(50, -1)
  await it.user.wheel(-100)
  await expect.poll(() => it.scroller.scrollTop).toBe(0)
})

test('or the other way round', async () => {
  const it = await stage({ rows: many(40), wheel: 'zoom', bars: [bar('x', 0, 40, 60)] })
  await it.user.move(50, 0)
  await it.user.wheel(-400)
  await expect.poll(() => it.drawn(RED)).toEqual([[26, 74]])
  await it.user.hold('Shift')
  await it.user.wheel(100)
  await expect.poll(() => it.drawn(RED)).toEqual([[16, 64]])
  await it.user.letGo('Shift')
  await it.user.wheel(0, -100)
  await expect.poll(() => it.drawn(RED)).toEqual([[26, 74]])
  await it.user.hold('Control')
  await it.user.wheel(100)
  await expect.poll(() => it.scroller.scrollTop).toBe(100)
  await it.user.letGo('Control')
})

test('many small parts of a turn are as much as one large one', async () => {
  const it = await stage({ wheel: 'zoom', bars: [bar('x', 0, 40, 60)] })
  await it.user.move(50, 0)
  for (let at = 0; at < 40; at++) await it.user.wheel(-10)
  await expect.poll(() => it.drawn(RED)).toEqual([[26, 74]])
})

test('the middle button pans, and presses nothing', async () => {
  const [onpick, onclick, onseek] = [vi.fn(), vi.fn(), vi.fn()]
  const it = await stage({ bars: [bar('x', 0, 5, 10)], frameWidth: 20 / 14, onpick, onclick, onseek })
  expect(it.drawn(RED)).toEqual([[10, 20]])
  await it.user.move(80, 0)
  await it.user.press('middle')
  await it.user.move(75, 0)
  expect(it.drawn(RED)).toEqual([[5, 15]])
  // Not further than there is something
  await it.user.move(90, 0)
  expect(it.drawn(RED)).toEqual([[10, 20]])
  await it.user.release('middle')
  await it.user.move(20, 0)
  expect(it.drawn(RED)).toEqual([[10, 20]])
  for (const never of [onpick, onclick, onseek]) expect(never).not.toHaveBeenCalled()
})

test('each view keeps its zoom and place, and a new one is as close as the last', async () => {
  const it = await stage({ viewKey: 'a', rows: many(40), bars: [bar('x', 0, 10, 15)], frameWidth: 20 / 14 })
  it.handle().fit({ start: 0, end: 25 })
  it.set({})
  expect(it.drawn(RED)).toEqual([[40, 60]])
  it.scroller.scrollTop = 200
  await vi.waitFor(() => expect(it.drawn(RED)).toEqual([]))
  it.set({ viewKey: 'b' })
  expect(it.scroller.scrollTop).toBe(0)
  await vi.waitFor(() => expect(it.drawn(RED)).toEqual([[40, 60]]))
  it.handle().fit()
  it.set({})
  expect(it.drawn(RED)).toEqual([[10, 15]])
  it.set({ viewKey: 'a' })
  expect(it.scroller.scrollTop).toBe(200)
  it.scroller.scrollTop = 0
  await vi.waitFor(() => expect(it.drawn(RED)).toEqual([[40, 60]]))
})

test('a view that has fewer rows than when it was left', async () => {
  const x = [bar('x', 0, 10, 20)]
  const it = await stage({ viewKey: 'a', rows: many(40), bars: x })
  it.scroller.scrollTop = 200
  await vi.waitFor(() => expect(it.drawn(RED)).toEqual([]))
  it.set({ viewKey: 'b', rows: many(4) })
  it.set({ viewKey: 'a' })
  expect(it.scroller.scrollTop).toBe(0)
  expect(it.drawn(RED)).toEqual([[10, 20]])
})

const nothing: Record<string, (user: Awaited<ReturnType<typeof stage>>['user']) => Promise<void>> = {
  'zooms out': async (user) => {
    await user.hold('Control')
    await user.wheel(100)
    await user.letGo('Control')
  },
  pans: async (user) => {
    await user.hold('Shift')
    await user.wheel(100)
    await user.letGo('Shift')
  },
}
for (const [what, act] of Object.entries(nothing)) {
  test(`who ${what} where all is seen already doesn’t bring the next one closer`, async () => {
    const it = await stage({
      bars: [bar('x', 0, 10, 20)],
      frameWidth: 10 / 14,
      viewKey: 'short',
      extent: { start: 0, end: 40 },
    })
    expect(it.drawn(RED)).toEqual([[25, 50]])
    await it.user.move(50, 0)
    await act(it.user)
    await soon(100)
    it.set({ viewKey: 'long', extent: { start: 0, end: 1000 } })
    expect(it.drawn(RED)).toEqual([[10, 20]])
  })
}

test('the setting for the width of a frame acts at once, also on what was panned or zoomed', async () => {
  const it = await stage({ bars: [bar('x', 0, 5, 10)], frameWidth: 20 / 14, viewKey: 'a' })
  await it.user.move(50, 0)
  await it.user.press('middle')
  await it.user.move(48, 0)
  await it.user.release('middle')
  // From frame 1 on
  expect(it.drawn(RED)).toEqual([[8, 18]])
  it.set({ frameWidth: 40 / 14 })
  expect(it.drawn(RED)).toEqual([[16, 36]])
  it.set({ viewKey: 'b' })
  expect(it.drawn(RED)).toEqual([[20, 40]])
  it.handle().fit({ start: 0, end: 20 })
  it.set({})
  expect(it.drawn(RED)).toEqual([[25, 50]])
  it.set({ frameWidth: 20 / 14 })
  expect(it.drawn(RED)).toEqual([[13, 25]])
  // And the next one is as close as this
  it.set({ viewKey: 'c' })
  expect(it.drawn(RED)).toEqual([[13, 25]])
})

test('an edit that makes everything longer doesn’t move the picture', async () => {
  const it = await stage({ bars: [bar('x', 0, 10, 20)] })
  it.handle().fit({ start: 0, end: 50 })
  it.set({ extent: { start: 0, end: 120 } })
  expect(it.drawn(RED)).toEqual([[20, 40]])
  it.set({ extent: { start: -10, end: 120 } })
  expect(it.drawn(RED)).toEqual([[20, 40]])
  // All of it stays all of it
  it.handle().fit()
  it.set({ extent: { start: 0, end: 50 } })
  expect(it.drawn(RED)).toEqual([[20, 40]])
})

test('nor does one that makes room on the left, when nothing was zoomed yet', async () => {
  const it = await stage({
    bars: [bar('x', 0, 0, 5, { selected: true }), bar('y', 1, 40, 45, { color: GREEN })],
    extent: { start: -10, end: 200 },
    frameWidth: 10 / 14,
    ondrag: () => {},
    oncommit: () => {},
  })
  await it.user.take([12, 0], [9, 0])
  const wider = {
    extent: { start: -13, end: 200 },
    bars: [bar('x', 0, -3, 2, { selected: true }), bar('y', 1, 40, 45, { color: GREEN })],
  }
  it.set(wider)
  expect(it.drawn(GREEN, 1)).toEqual([[50, 55]])
  await it.user.release()
  await soon(350)
  expect(it.drawn(GREEN, 1)).toEqual([[50, 55]])
  // Undone
  it.set({ extent: { start: -10, end: 200 }, bars: [...wider.bars] })
  expect(it.drawn(GREEN, 1)).toEqual([[50, 55]])
})

test('what an editor does to the view while something is held waits, or the drag would go along', async () => {
  const [onpick, oncommit] = [vi.fn(), vi.fn()]
  const it = await stage({ bars: [bar('x', 0, 45, 65)], frameWidth: 20 / 14, onpick, oncommit })
  // The view goes from 0 to 50. The editor shows whatever gets selected
  const begins = () => it.drawn(RED)[0]![0]
  onpick.mockImplementation(() => {
    it.set({ bars: [bar('x', 0, 45, 65, { selected: true })] })
    it.handle().reveal({ row: 0, from: 45, to: 65 })
  })
  // By a quarter of a frame
  await it.user.take([95, 0], [95.5, 0])
  expect(begins()).toBe(90)
  await it.user.release()
  expect(oncommit).not.toHaveBeenCalled()
  await vi.waitFor(() => expect(begins()).toBe(60))
  // Not on something else that is shown by then
  await it.user.press()
  it.handle().fit({ start: 45, end: 65 })
  it.set({ viewKey: 'other' })
  await it.user.release()
  await soon()
  expect(begins()).toBe(90)
})

test('turning the wheel that is held down to pan doesn’t make the picture jump', async () => {
  const it = await stage({ bars: [bar('x', 0, 60, 62)], wheel: 'zoom' })
  it.handle().fit({ start: 20, end: 80 })
  await it.user.move(80, 1)
  await it.user.press('middle')
  await it.user.move(79, 1)
  await it.user.wheel(-100)
  await soon()
  const [[before]] = it.drawn(RED) as [[number, number]]
  await it.user.move(79, 1, { x: 1 })
  const [[after]] = it.drawn(RED) as [[number, number]]
  expect(Math.abs(after - before)).toBeLessThanOrEqual(1)
})

test('nothing is painted in playback, also when all props come as one object', async () => {
  const it = await stage({ bars: [bar('x', 0, 10, 20)], playhead: 0, playing: true, frameWidth: 20 / 14 })
  const real = CanvasRenderingContext2D.prototype.setTransform
  const painted = vi.fn()
  CanvasRenderingContext2D.prototype.setTransform = function (this: CanvasRenderingContext2D, ...to: never[]) {
    painted()
    return (real as (...to: never[]) => void).apply(this, to)
  }
  onTestFinished(() => void (CanvasRenderingContext2D.prototype.setTransform = real))
  for (let playhead = 1; playhead <= 5; playhead++) it.set({ playhead })
  expect(it.frameOf('.playhead')).toBe(10)
  expect(painted).not.toHaveBeenCalled()
})

test('reveals what was selected elsewhere, and moves nothing that is seen already', async () => {
  const it = await stage({ rows: many(40), bars: [bar('x', 30, 80, 85), bar('y', 2, 0, 2)], frameWidth: 20 / 14 })
  it.handle().reveal({ row: 2, from: 10, to: 20 })
  it.set({})
  expect(it.drawn(RED, 2)).toEqual([[0, 4]])
  it.handle().reveal({ row: 30, from: 80, to: 85 })
  await vi.waitFor(() => expect(it.scroller.scrollTop).toBeGreaterThan(0))
  const row = 30 - it.scroller.scrollTop / 20
  expect(row).toBeGreaterThanOrEqual(0)
  expect(row * 20 + 20).toBeLessThanOrEqual(it.scroller.clientHeight)
  await vi.waitFor(() => expect(it.drawn(RED, row)).toHaveLength(1))
})

test('the view follows the playhead until the user goes elsewhere', async () => {
  const it = await stage({ frameWidth: 50 / 14, playhead: 5, playing: true, wheel: 'zoom' })
  expect(it.frameOf('.playhead')).toBe(25)
  it.set({ playhead: 25 })
  const there = it.frameOf('.playhead')
  expect(there).toBeGreaterThanOrEqual(0)
  expect(there).toBeLessThan(50)
  await it.user.move(50, 2)
  await it.user.hold('Shift')
  await it.user.wheel(3000)
  await it.user.letGo('Shift')
  await vi.waitFor(() => expect(it.frameOf('.playhead')).toBeLessThan(0))
  it.set({ playhead: 26 })
  expect(it.frameOf('.playhead')).toBeLessThan(0)
  it.set({ playing: false })
  it.set({ playing: true, playhead: 27 })
  expect(it.frameOf('.playhead')).toBeGreaterThanOrEqual(0)
  // Paused it only moves by itself
  it.set({ playing: false, playhead: 90 })
  expect(it.frameOf('.playhead')).toBeGreaterThan(100)
})

test('a right click picks what isn’t selected, and only then asks for its menu', async () => {
  const said: unknown[] = []
  const it = await stage({
    bars: [bar('x', 0, 10, 20), bar('y', 1, 10, 20, { selected: true }), bar('z', 2, 10, 20, { locked: true })],
    onpick: (pick) => {
      said.push(pick)
      return new Promise(() => {})
    },
    menu: (hit) => {
      said.push(hit.on === 'bar' ? hit.bar.id : hit.on)
      return [{ label: 'Remove', onselect: () => said.push('removed') }]
    },
  })
  const open = async (...at: [number, number]) => {
    said.length = 0
    await it.user.move(...at)
    await it.user.press('right')
    await it.user.release('right')
    await expect.element(page.getByRole('menuitem', { name: 'Remove' })).toBeVisible()
    return [...said]
  }
  expect(await open(15, 1)).toEqual(['y'])
  await page.getByRole('menuitem', { name: 'Remove' }).click()
  expect(said.at(-1)).toBe('removed')
  expect(document.activeElement).toBe(it.root)
  expect(await open(15, 0)).toEqual([{ kind: 'only', id: 'x' }, 'x'])
  await userEvent.keyboard('{Escape}')
  expect(await open(15, 0)).toEqual(['x'])
  await userEvent.keyboard('{Escape}')
  expect(await open(15, 2)).toEqual(['z'])
  await userEvent.keyboard('{Escape}')
  expect(await open(50, 3)).toEqual(['track'])
  await userEvent.keyboard('{Escape}')
  expect(await open(50, -1)).toEqual(['ruler'])
  await userEvent.keyboard('{Escape}')
  // From the keyboard it belongs to what is selected
  said.length = 0
  await userEvent.keyboard('{Shift>}{F10}{/Shift}')
  await expect.element(page.getByRole('menuitem', { name: 'Remove' })).toBeVisible()
  expect(said).toEqual(['x'])
})

test('an editor can open something of its own', async () => {
  const menu = vi.fn(() => [])
  const oncontext = vi.fn(() => true)
  const it = await stage({ bars: [bar('x', 0, 10, 20, { selected: true })], menu, oncontext })
  await it.user.move(15, 0)
  await it.user.press('right')
  await it.user.release('right')
  expect(oncontext).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ on: 'bar' }), { x: 256, y: 34 })
  expect(menu).not.toHaveBeenCalled()
})

test('a tooltip comes once the pointer rests, and goes with it', async () => {
  stopClock()
  const tip = vi.fn((hit: Hit) => (hit.on === 'bar' ? `About ${hit.bar.id}` : undefined))
  const it = await stage({ bars: [bar('x', 0, 10, 20), bar('y', 0, 30, 40)], tip })
  const shown = () => document.querySelector('.hint')?.textContent
  await it.user.move(12, 0)
  await it.user.move(13, 0)
  expect(shown()).toBeUndefined()
  await vi.advanceTimersByTimeAsync(400)
  expect(shown()).toBe('About x')
  await it.user.move(14, 0)
  expect(shown()).toBe('About x')
  await it.user.move(35, 0)
  expect(shown()).toBeUndefined()
  await vi.advanceTimersByTimeAsync(400)
  expect(shown()).toBe('About y')
  // What was there has gone
  it.set({ bars: [bar('x', 0, 30, 40)] })
  expect(shown()).toBeUndefined()
  await vi.advanceTimersByTimeAsync(400)
  expect(shown()).toBe('About x')
  await it.user.press()
  expect(shown()).toBeUndefined()
  await it.user.release()
  await vi.advanceTimersByTimeAsync(400)
  expect(shown()).toBeUndefined()
})

test('the names of the rows', async () => {
  const [onlabel, onfold, onpick] = [vi.fn(), vi.fn(), vi.fn()]
  const it = await stage({
    rows: [
      { id: 'a', label: 'Actor', open: true },
      { id: 'b', label: 'Position', depth: 1 },
      { id: 'c', label: 'Camera', open: false },
    ],
    onlabel,
    onfold,
    onpick,
  })
  await it.user.click(0, 0, { x: -98 })
  await it.user.click(0, 2, { x: -98 })
  expect(onfold.mock.calls).toEqual([
    [0, false],
    [2, true],
  ])
  await it.user.hold('Control')
  await it.user.click(0, 1, { x: -30 })
  await it.user.letGo('Control')
  await it.user.click(0, 2, { x: -30 })
  expect(onlabel.mock.calls).toEqual([
    [1, { shift: false, ctrl: true, alt: false }],
    [2, { shift: false, ctrl: false, alt: false }],
  ])
  expect(onpick).not.toHaveBeenCalled()
})

test('its keys, and those it leaves to the shell', async () => {
  const actions = { play: vi.fn(), step: vi.fn(), start: vi.fn(), end: vi.fn() }
  const it = await stage({ actions })
  const reached = shell()
  await it.user.click(5, 0)
  expect(document.activeElement).toBe(it.root)
  await it.user.keys(' {ArrowLeft}{ArrowRight}{Shift>}{ArrowRight}{/Shift},.{Home}{End}')
  expect(actions.step.mock.calls).toEqual([[-1], [1], [10], [-1], [1]])
  for (const once of [actions.play, actions.start, actions.end]) expect(once).toHaveBeenCalledOnce()
  expect(reached).toEqual(['Shift'])
  // Held down it plays once
  it.root.dispatchEvent(new KeyboardEvent('keydown', { key: ' ', repeat: true, bubbles: true, cancelable: true }))
  expect(actions.play).toHaveBeenCalledOnce()
  reached.length = 0
  await it.user.keys('{Control>}d{ArrowRight}{/Control}{Delete}f{Escape}')
  expect(reached).toEqual(['Control', 'd', 'ArrowRight', 'Delete', 'f', 'Escape'])
  // Without an action the key belongs to others
  it.set({ actions: { step: actions.step } })
  reached.length = 0
  await it.user.keys(' {Home}')
  expect(reached).toEqual([' ', 'Home'])
  expect(actions.play).toHaveBeenCalledOnce()
})

test('no shortcut acts during a drag', async () => {
  const play = vi.fn()
  const it = await stage({ bars: [bar('x', 0, 10, 20, { selected: true })], actions: { play }, oncommit: () => {} })
  const reached = shell()
  await it.user.take([12, 0], [15, 0])
  await it.user.keys('{Delete}{Control>}z{/Control} ')
  expect(reached).toEqual([])
  expect(play).not.toHaveBeenCalled()
  await it.user.release()
  await it.user.keys('{Delete}')
  expect(reached).toEqual(['Delete'])
})

test('asks for what isn’t loaded, one question at a time', async () => {
  const answers = [promised(), promised(), promised()]
  const asked: TimelineWindow[] = []
  const it = await stage({ rows: many(100), frameWidth: 50 / 14 })
  it.set({ onwindow: (window) => answers[asked.push(window) - 1]!.promise })
  const high = it.scroller.clientHeight / 20
  await vi.waitFor(() => expect(asked).toHaveLength(1))
  expect(asked[0]).toEqual({
    firstRow: 0,
    lastRow: Math.ceil(high) + Math.ceil(Math.ceil(high) / 2),
    from: -10,
    to: 30,
    perPixel: 1 / 50,
  })
  // Two moves while it is on its way are one question afterwards
  it.handle().reveal({ from: 50, to: 51 })
  it.set({})
  it.handle().reveal({ from: 80, to: 81 })
  it.set({})
  expect(asked).toHaveLength(1)
  answers[0]!.resolve()
  await vi.waitFor(() => expect(asked).toHaveLength(2))
  expect(asked[1]!.from).toBeLessThanOrEqual(80)
  expect(asked[1]!.to).toBeGreaterThanOrEqual(81)
  answers[1]!.resolve()
  await answers[1]!.promise
  // Within what is there
  it.handle().reveal({ from: 79, to: 80 })
  it.set({})
  await Promise.resolve()
  expect(asked).toHaveLength(2)
  // The same place on something else
  it.set({ target: 'two' })
  await vi.waitFor(() => expect(asked).toHaveLength(3))
})

test('another target doesn’t wait for what the one before needed, and what has failed is asked for again', async () => {
  const seen = unhandled()
  const first = promised()
  const asked = vi.fn((_: TimelineWindow): unknown => first.promise)
  const it = await stage({ onwindow: asked, frameWidth: 50 / 14 })
  await vi.waitFor(() => expect(asked).toHaveBeenCalledOnce())
  asked.mockImplementation(() => Promise.reject(refused()))
  it.set({ target: 'two' })
  await vi.waitFor(() => expect(seen).toHaveBeenCalledOnce())
  await soon()
  // Not again and again
  expect(asked).toHaveBeenCalledTimes(2)
  first.resolve()
  await soon()
  expect(asked).toHaveBeenCalledTimes(2)
  asked.mockImplementation(() => Promise.resolve())
  it.handle().reveal({ from: 20, to: 21 })
  await vi.waitFor(() => expect(asked).toHaveBeenCalledTimes(3))
  it.handle().reveal({ from: 21, to: 22 })
  await soon()
  expect(asked).toHaveBeenCalledTimes(3)
})

test('moved in the page while scrolled, it shows and hits the same rows', async () => {
  const onpick = vi.fn()
  const it = await stage({ rows: many(60), onpick })
  it.scroller.scrollTop = 200
  await soon()
  const outer = it.root.closest<HTMLElement>('.stage')!
  const [parent, other] = [outer.parentElement!, document.createElement('div')]
  parent.append(other)
  onTestFinished(() => void parent.prepend(outer))
  other.append(outer)
  await soon()
  const box = (first: number) => expect.objectContaining({ rows: [first, first + 2] }) as unknown
  await it.user.drag([5, 2], [40, 4])
  expect(onpick).toHaveBeenLastCalledWith(box(12), 'one')
  // Gone for a while, and then its scrollbar is right too
  outer.remove()
  await soon()
  parent.append(outer)
  await vi.waitFor(() => expect(it.scroller.scrollTop).toBe(200))
  await it.user.drag([5, 2], [40, 4])
  expect(onpick).toHaveBeenLastCalledWith(box(12), 'one')
})

test('a browser that scrolls above the top for a moment, as on a Mac', async () => {
  const it = await stage({ rows: many(60), bars: [bar('x', 0, 10, 20)] })
  Object.defineProperty(it.scroller, 'scrollTop', { get: () => -7, set: () => {}, configurable: true })
  it.scroller.dispatchEvent(new Event('scroll'))
  it.set({ bars: [bar('x', 0, 30, 40)] })
  expect(it.drawn(RED)).toEqual([[30, 40]])
})

test('hidden in a drag it sends nothing, also when nobody says that the focus is lost', async () => {
  const [oncommit, oncancel] = [vi.fn(), vi.fn()]
  const it = await stage({ bars: [bar('x', 0, 10, 20, { selected: true })], ondrag: () => {}, oncommit, oncancel })
  const keep = (event: Event) => event.stopImmediatePropagation()
  for (const type of ['focusout', 'blur']) {
    addEventListener(type, keep, true)
    onTestFinished(() => removeEventListener(type, keep, true))
  }
  await it.user.take([12, 0], [17, 0])
  it.find('.stage').style.display = 'none'
  await vi.waitFor(() => expect(oncancel).toHaveBeenCalledOnce())
  await it.user.move(18, 0)
  await it.user.release()
  expect(oncommit).not.toHaveBeenCalled()
})

test('a band over the rows only, and one over the ruler too', async () => {
  const it = await stage({ bands: [{ from: 10, to: 20, color: GREEN, over: true, ruler: false }] })
  const ruler = it.find<HTMLCanvasElement>('.ruler canvas')
  const onRuler = () => [...ruler.getContext('2d')!.getImageData(6 + 150, 1, 1, 1).data].slice(0, 3).join(', ')
  expect(it.drawn(GREEN, 2)).toEqual([[10, 20]])
  expect(`rgb(${onRuler()})`).not.toBe(GREEN)
  it.set({ bands: [{ from: 10, to: 20, color: GREEN }] })
  expect(`rgb(${onRuler()})`).toBe(GREEN)
})

test('no name of a bar is cut inside of a character', async () => {
  const texts: string[] = []
  const real = CanvasRenderingContext2D.prototype.fillText
  CanvasRenderingContext2D.prototype.fillText = function (this: CanvasRenderingContext2D, text, x, y) {
    texts.push(text)
    real.call(this, text, x, y)
  }
  onTestFinished(() => void (CanvasRenderingContext2D.prototype.fillText = real))
  const label = '😀'.repeat(12)
  await stage({ bars: Array.from({ length: 10 }, (_, at) => bar(at, 0, at * 10, at * 10 + 6 + at / 3, { label })) })
  expect(texts.filter((text) => text.startsWith('😀'))).not.toHaveLength(0)
  expect(texts.filter((text) => /\p{Surrogate}/u.test(text))).toEqual([])
})

test('a new theme and another scale are there at once', async () => {
  const it = await stage({
    bars: [bar('x', 0, 10, 20, { color: 'var(--ImGui_Default_Text_Color)' })],
    marks: [mark('m', 1, 50, { color: BLUE })],
  })
  try {
    setTheme({ ImGui_Default_Text_Color: [1, 0, 0, 1] })
    await vi.waitFor(() => expect(it.drawn('rgb(255, 0, 0)')).toEqual([[10, 20]]))
    const wide = it.drawn(BLUE, 1)[0]!
    expect(wide[0]).toBeGreaterThanOrEqual(49)
    setLook({ Interface_UI_Scale: 2 })
    await vi.waitFor(() => expect(it.find('.ruler').offsetHeight).toBe(48))
  } finally {
    setTheme({})
    setLook({ Interface_UI_Scale: 1 })
  }
})

test('the bar at the bottom pans, and a press on its middle or beside it doesn’t jump further than there', async () => {
  const it = await stage({ bars: [bar('x', 0, 0, 10), bar('y', 0, 90, 100, { color: GREEN })], frameWidth: 20 / 14 })
  const pan = it.find('.pan > .bar')
  const { top, left, width } = pan.getBoundingClientRect()
  /** A place on the bar in frames of everything, as from the pointer's rows. */
  const at = (frame: number): [number, number, { x: number; y: number }] => {
    const [x, y] = [left + (frame / 100) * width, top + 4]
    return [0, 0, { x: x - 106, y: y - 34 }]
  }
  // The view is from 0 to 50
  await it.user.take(at(40), at(41), at(60))
  expect([it.drawn(RED), it.drawn(GREEN)]).toEqual([[], []])
  await it.user.release()
  // Taken by its middle again: from 20 to 70
  await it.user.take(at(45), at(46))
  await it.user.move(...at(75))
  expect(it.drawn(GREEN)).toEqual([[80, 100]])
  await it.user.release()
  // Beside it: the view goes there
  await it.user.click(...at(5))
  expect(it.drawn(RED)).toEqual([[0, 20]])
})

test('an animation that was panned keeps its zoom while another one is zoomed', async () => {
  const it = await stage({
    bars: [bar('x', 0, 10, 15)],
    extent: { start: 0, end: 1000 },
    frameWidth: 10 / 14,
    viewKey: 'a',
  })
  await it.user.move(50, 0)
  await it.user.press('middle')
  await it.user.move(45, 0)
  await it.user.release('middle')
  expect(it.drawn(RED)).toEqual([[5, 10]])
  it.set({ viewKey: 'b' })
  it.handle().zoom(2)
  it.set({})
  it.set({ viewKey: 'a' })
  expect(it.drawn(RED)).toEqual([[5, 10]])
})

test('one that was only looked at keeps it too, as in C#', async () => {
  const it = await stage({
    bars: [bar('x', 0, 10, 15)],
    extent: { start: 0, end: 1000 },
    frameWidth: 10 / 14,
    viewKey: 'a',
  })
  expect(it.drawn(RED)).toEqual([[10, 15]])
  it.set({ viewKey: 'b' })
  it.handle().fit({ start: 0, end: 50 })
  it.set({})
  expect(it.drawn(RED)).toEqual([[20, 30]])
  it.set({ viewKey: 'a' })
  expect(it.drawn(RED)).toEqual([[10, 15]])
})
