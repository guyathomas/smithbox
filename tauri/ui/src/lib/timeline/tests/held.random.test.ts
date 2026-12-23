/** Seeded orders of keys, presses and what breaks them off, against a simple model of what has to be told. */
import { expect, test } from 'vitest'
import { random } from './random'
import { bar, stage } from './stage'

async function run(seed: number, live: boolean) {
  const next = random(seed)
  const some = (count: number) => Math.floor(next() * count)
  const said: string[] = []
  const expected: string[] = []
  const steps: string[] = []
  let at = 50
  let target = 'one'
  let selected = true
  const bars = (by = 0) => [
    bar('x', 0, at + by, at + by + 10, { selected }),
    bar('y', 1, 10, 20, { selected: !selected }),
  ]
  const it = await stage({
    bars: bars(),
    ...(live && { ondrag: (drag, target) => void said.push(`drag ${(drag as { by: number }).by} ${target}`) }),
    oncommit: (drag, target) => {
      said.push(`commit ${drag.id} ${(drag as { by: number }).by} ${target}`)
      return new Promise(() => {})
    },
    oncancel: () => void said.push('cancel'),
    onpick: () => new Promise(() => {}),
    nudge: () => (selected ? 'x' : undefined),
    actions: { play: () => said.push('play'), step: (by) => said.push(`step ${by}`) },
    limit: (drag) => (drag.kind === 'move' ? { ...drag, by: Math.max(Math.min(drag.by, 12), -12) } : drag),
  })
  const reach = (event: KeyboardEvent) => void (!event.defaultPrevented && said.push(`shell ${event.key}`))
  addEventListener('keydown', reach)
  it.handle().focus()
  const press = (type: 'keydown' | 'keyup', key: string, more: KeyboardEventInit = {}) =>
    it.root.dispatchEvent(new KeyboardEvent(type, { key, code: key, bubbles: true, cancelable: true, ...more }))
  const box = it.find('.frame').getBoundingClientRect()
  const point = (type: string, frame: number, buttons: number) =>
    (type === 'pointerdown' ? it.find('.scroller') : document).dispatchEvent(
      new PointerEvent(type, {
        pointerId: 1,
        isPrimary: true,
        bubbles: true,
        cancelable: true,
        button: type === 'pointermove' ? -1 : 0,
        buttons,
        clientX: box.left + 106 + frame * 10,
        clientY: box.top + 24 + 10,
      }),
    )

  // The model
  let held: { by: number; keys: Set<string>; sent: boolean } | undefined
  let mouse: { from: number; by: number; dragging: boolean; sent: boolean } | undefined
  const limited = (by: number) => Math.max(Math.min(by, 12), -12)
  const nudge = (by: number) => {
    const to = limited(held!.by + by)
    if (to !== held!.by && live) expected.push(`drag ${to} ${target}`)
    if (to !== held!.by) held!.sent = true
    held!.by = to
  }
  const end = (how: 'commit' | 'cancel') => {
    const one = held ?? (mouse?.dragging ? mouse : undefined)
    held = mouse = undefined
    if (!one) return
    if (how === 'commit' && one.by) {
      expected.push(`commit x ${one.by} ${target}`)
      at += one.by
    } else if (one.sent) expected.push('cancel')
  }
  /** What has the keyboard goes elsewhere. */
  const leave = () => end(held ? 'commit' : 'cancel')

  for (let turn = 0; turn < 40; turn++) {
    const down = [...(held?.keys ?? [])]
    const what = some(14)
    steps.push(String(what))
    if (at < 20 || at > 75) at = 50
    if (what < 4) {
      const [key, one] = some(2) ? (['ArrowRight', 1] as const) : (['ArrowLeft', -1] as const)
      const shiftKey = some(4) === 0
      const by = one * (shiftKey ? 10 : 1)
      const repeat = !!held?.keys.has(key) || some(5) === 0
      if (!mouse) {
        if (held) {
          held.keys.add(key)
          nudge(by)
        } else if (selected) {
          if (!repeat) {
            held = { by: 0, keys: new Set([key]), sent: false }
            nudge(by)
          }
        } else expected.push(`step ${by}`)
      }
      press('keydown', key, { shiftKey, repeat })
    } else if (what === 4 && down.length) {
      const key = down[some(down.length)]!
      held!.keys.delete(key)
      if (!held!.keys.size) end('commit')
      press('keyup', key)
    } else if (what === 5) {
      const key = some(2) ? 'Delete' : ' '
      if (!mouse) {
        end('commit')
        expected.push(key === ' ' ? 'play' : 'shell Delete')
      }
      press('keydown', key)
      press('keyup', key)
    } else if (what === 6) {
      const free = !held && !mouse
      end('cancel')
      if (free) expected.push('shell Escape')
      press('keydown', 'Escape')
      press('keyup', 'Escape')
    } else if (what === 7) {
      leave()
      if (some(2)) it.root.blur()
      else dispatchEvent(new Event('blur'))
      it.handle().focus()
    } else if (what === 8) {
      leave()
      target = target === 'one' ? 'two' : 'one'
      it.set({ target, bars: bars() })
    } else if (what === 9) {
      end('cancel')
      it.handle().cancel()
    } else if (what === 10 && selected) {
      end('cancel')
      selected = false
      it.set({ bars: bars() })
    } else if (what === 11 && !held && !mouse && selected) {
      mouse = { from: at + 5, by: 0, dragging: false, sent: false }
      point('pointerdown', at + 5, 1)
    } else if (what === 12 && mouse) {
      const by = some(9) - 4
      if (by && !mouse.dragging) mouse.dragging = true
      const to = limited(by)
      if (mouse.dragging && to !== mouse.by) {
        if (live) expected.push(`drag ${to} ${target}`)
        mouse.sent = true
        mouse.by = to
      }
      point('pointermove', mouse.from + by, 1)
    } else if (what === 13 && mouse) {
      if (mouse.dragging) end('commit')
      mouse = undefined
      point('pointerup', 0, 0)
    }
    const wrong = JSON.stringify(said) !== JSON.stringify(expected)
    if (wrong) break
    if (what !== 10 && !selected && !some(3)) selected = true
    // Rust has done all of it
    const now = held ?? mouse
    it.set({ target: `${target}` })
    if (!now) {
      // Nothing that was asked is waited for: as if another target had come and gone
      it.set({ viewKey: `${turn}`, bars: bars() })
    } else if (live) it.set({ bars: bars(now.by) })
  }
  leave()
  it.remove()
  removeEventListener('keydown', reach)
  return { said, expected, steps: steps.join(' ') }
}

for (const live of [false, true]) {
  test(`whatever ends a held arrow or a drag, it is told once: ${live ? 'with' : 'without'} ondrag`, async () => {
    for (let seed = 1; seed <= 60; seed++) {
      const { said, expected, steps } = await run(seed, live)
      expect(said, `seed ${seed}, steps ${steps}`).toEqual(expected)
    }
  }, 100_000)
}
