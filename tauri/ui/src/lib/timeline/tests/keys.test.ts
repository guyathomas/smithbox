/** Arrow keys that are held down. What the systems send is made up here, because a test can't press these keys itself. */
import { expect, test, vi } from 'vitest'
import { bar, GREEN, mark, RED, shell, soon, stage } from './stage'

type It = Awaited<ReturnType<typeof stage>>
const key = (it: It, type: 'keydown' | 'keyup', key: string, more: KeyboardEventInit = {}) =>
  it.root.dispatchEvent(new KeyboardEvent(type, { key, code: key, bubbles: true, cancelable: true, ...more }))
const move = (id: string, by: number) => ({ kind: 'move', id, by, copy: false })

test('a key that is still down doesn’t go on with something else', async () => {
  const [oncommit, step] = [vi.fn(() => new Promise(() => {})), vi.fn()]
  let first = 'x'
  const it = await stage({
    bars: [bar('x', 0, 10, 20, { selected: true })],
    oncommit,
    nudge: () => first,
    actions: { step },
  })
  it.handle().focus()
  key(it, 'keydown', 'ArrowRight')
  key(it, 'keydown', 'ArrowRight', { repeat: true })
  first = 'other'
  it.set({ target: 'two', bars: [bar('other', 0, 50, 60, { selected: true })] })
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(move('x', 2), 'one')
  for (let at = 0; at < 2; at++) key(it, 'keydown', 'ArrowRight', { repeat: true })
  key(it, 'keyup', 'ArrowRight')
  expect(oncommit).toHaveBeenCalledOnce()
  expect(step).not.toHaveBeenCalled()
  key(it, 'keydown', 'ArrowRight')
  key(it, 'keyup', 'ArrowRight')
  expect(oncommit).toHaveBeenCalledTimes(2)
  expect(oncommit).toHaveBeenLastCalledWith(move('other', 1), 'two')
})

const releases: Record<string, (it: It) => void> = {
  // With NumLock the key is an arrow only for as long as Shift is down
  'on the number pad, with Shift let go first': (it) => {
    key(it, 'keydown', 'Shift', { shiftKey: true })
    key(it, 'keydown', 'ArrowRight', { code: 'Numpad6', shiftKey: true })
    key(it, 'keyup', 'Shift')
    key(it, 'keyup', '6', { code: 'Numpad6' })
  },
  'on a Mac, while Cmd was down': (it) => {
    key(it, 'keydown', 'ArrowRight')
    key(it, 'keydown', 'Meta', { metaKey: true })
    key(it, 'keyup', 'Meta')
  },
}
for (const [how, act] of Object.entries(releases)) {
  test(`the release of a key is seen ${how}`, async () => {
    const [oncommit, onpick] = [vi.fn(), vi.fn()]
    const it = await stage({
      bars: [bar('x', 0, 10, 20, { selected: true }), bar('y', 1, 10, 20)],
      oncommit,
      onpick,
      nudge: () => 'x',
    })
    const reached = shell()
    it.handle().focus()
    act(it)
    expect(oncommit).toHaveBeenCalledOnce()
    key(it, 'keydown', 'Delete')
    expect(reached).toContain('Delete')
    await it.user.click(15, 1)
    expect(onpick).toHaveBeenCalledOnce()
  })
}

test('it ends with its item', async () => {
  const oncommit = vi.fn()
  const it = await stage({ bars: [bar('x', 0, 10, 20, { selected: true })], oncommit, nudge: () => 'x' })
  it.handle().focus()
  key(it, 'keydown', 'ArrowRight')
  it.set({ bars: [] })
  key(it, 'keyup', 'ArrowRight')
  expect(oncommit).not.toHaveBeenCalled()
})

test('taps that come faster than the items are all sent, also when the ids change with them', async () => {
  const oncommit = vi.fn(() => Promise.resolve())
  const key10 = (at: number) => mark(`0/${at}`, 0, at, { selected: true })
  const it = await stage({ marks: [key10(10)], oncommit, nudge: () => '0/10' })
  it.handle().focus()
  key(it, 'keydown', 'ArrowRight')
  key(it, 'keyup', 'ArrowRight')
  key(it, 'keydown', 'ArrowRight')
  // Those after the first tap come while the key is down for the second
  it.set({ marks: [key10(11)] })
  await soon()
  key(it, 'keyup', 'ArrowRight')
  expect(oncommit).toHaveBeenCalledTimes(2)
  expect(it.drawn(RED).map(([from, to]) => (from + to) / 2)).toEqual([12])
})

test('it moves what is shown as selected, not what the editor still has', async () => {
  const [oncommit, step] = [vi.fn(), vi.fn()]
  const it = await stage({
    bars: [bar('x', 0, 10, 20), bar('y', 1, 10, 20, { color: GREEN, selected: true })],
    onpick: () => new Promise(() => {}),
    oncommit,
    nudge: () => 'y',
    actions: { step },
  })
  await it.user.click(15, 0)
  await it.user.keys('{ArrowRight}')
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(move('x', 1), 'one')
  // Nothing is selected any more
  await it.user.click(50, 2)
  await it.user.keys('{ArrowRight}')
  expect(oncommit).toHaveBeenCalledOnce()
  expect(step).toHaveBeenCalledExactlyOnceWith(1)
})

test('with Alt it steps too when there is nothing to move', async () => {
  const step = vi.fn()
  const it = await stage({ actions: { step }, nudge: () => undefined, oncommit: () => {} })
  const reached = shell()
  it.handle().focus()
  await it.user.keys('{Alt>}{ArrowLeft},{/Alt}')
  expect(step).toHaveBeenCalledExactlyOnceWith(-1)
  expect(reached).toEqual(['Alt', ','])
})
