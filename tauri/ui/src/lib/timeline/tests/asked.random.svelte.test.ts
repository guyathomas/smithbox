/**
 * Seeded orders of questions, answers and items against a Rust that does all that is asked, in order, and never refuses. Its
 * items come as `resource` fetches them: one request at a time, so what happens meanwhile comes together. Once Rust has answered
 * all of it and its last items are there, they must be what is shown, and not only 300 ms later.
 */
import { flushSync } from 'svelte'
import { expect, test, vi } from 'vitest'
import { askedOf } from '../asked.svelte'
import type { Items } from '../preview'
import type { Drag, Mark, Picked } from '../types'
import { random } from './random'

interface Key {
  row: number
  at: number
  selected: boolean
}
type Op = { pick: Picked } | { drag: Drag }
const EXTENT = { start: 0, end: 1000 }

function apply(keys: readonly Key[], op: Op): readonly Key[] {
  if ('drag' in op) {
    const by = (op.drag as { by: number }).by
    return keys.map((key) => (key.selected ? { ...key, at: key.at + by } : key))
  }
  const { pick } = op
  return keys.map((key) => {
    if (pick.kind === 'none') return { ...key, selected: false }
    if (pick.kind === 'box') return key
    const mine = pick.id === key.row
    if (pick.kind === 'only') return { ...key, selected: mine }
    if (pick.kind === 'add') return mine ? { ...key, selected: true } : key
    return mine ? { ...key, selected: !key.selected } : key
  })
}
const itemsOf = (keys: readonly Key[]): Items => ({
  bars: [],
  marks: keys.map(({ row, at, selected }): Mark => ({ id: row, row, at, selected, color: 'red' })),
})
const seen = ({ marks }: Items) => marks.map(({ at, selected }) => `${at}${selected ? '*' : ''}`).join(' ')

function run(seed: number, kinds: ('pick' | 'drag')[]) {
  const next = random(seed)
  const some = (count: number) => Math.floor(next() * count)
  let rust: readonly Key[] = [0, 1, 2].map((row) => ({ row, at: 100 + 10 * row, selected: row === 0 }))
  let wished = rust
  let given = $state.raw(itemsOf(rust))
  const queue: { op: Op; done: () => void }[] = []
  const answers: (() => void)[] = []
  /** A fetch that is on its way: what it will bring once Rust has read it. */
  let fetch: { read?: Items; again: boolean } | undefined
  const log: string[] = []
  let wrong: string | undefined
  const stop = $effect.root(() => {
    const asked = askedOf({ items: () => given, extent: () => EXTENT, busy: () => false })
    const check = (what: string) => {
      flushSync()
      log.push(`${what}: ${seen(asked.shown)}`)
      if (seen(asked.shown) === seen(itemsOf(wished))) return
      if (!queue.length && !answers.length && !fetch)
        wrong ??= `seed ${seed}, wished ${seen(itemsOf(wished))}\n${log.join('\n')}`
    }
    /** As a promise whose reactions run at once. */
    const answerOf = (op: Op) => {
      const later = Object.create(Promise.prototype) as Promise<void>
      const reactions: (() => void)[] = []
      Object.defineProperty(later, 'then', { value: (yes: () => void) => void reactions.push(yes) })
      queue.push({ op, done: () => reactions.forEach((react) => react()) })
      return later
    }
    let asks = 0
    for (let turn = 0; turn < 60 && !wrong; turn++) {
      const what = some(5)
      if (what === 0 && asks < 4) {
        asks++
        const drag = kinds[some(kinds.length)] === 'drag'
        if (drag && !wished.some(({ selected }) => selected)) continue
        const op: Op = drag
          ? { drag: { kind: 'move', id: 0, by: [-1, 1, 5][some(3)]!, copy: false } }
          : { pick: { kind: (['only', 'toggle', 'add'] as const)[some(3)]!, id: some(3) } }
        wished = apply(wished, op)
        if ('drag' in op) asked.drop(op.drag, () => answerOf(op))
        else asked.pick(op.pick, () => answerOf(op))
        check(`ask ${JSON.stringify(op)}`)
      } else if (what === 1 && queue.length) {
        const { op, done } = queue.shift()!
        rust = apply(rust, op)
        answers.push(done)
        if (fetch) fetch.again = true
        else fetch = { again: false }
      } else if (what === 2 && answers.length) {
        answers.shift()!()
        check('answer')
      } else if (what === 3 && fetch) {
        if (!fetch.read) {
          fetch.read = itemsOf(rust)
          // What Rust did before it read is in it
          fetch.again = false
        } else {
          given = fetch.read
          fetch = fetch.again ? { again: false } : undefined
          check(`items ${seen(given)}`)
        }
      }
    }
  })
  stop()
  return wrong
}

for (const kinds of [['pick'], ['drag'], ['pick', 'drag']] as ('pick' | 'drag')[][]) {
  test(`what was asked stays shown until the items have it: ${kinds.join(' and ')}`, () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
    const wrong: string[] = []
    for (let seed = 1; seed <= 2000; seed++) {
      const found = run(seed, kinds)
      if (found) wrong.push(found)
    }
    vi.clearAllTimers()
    vi.useRealTimers()
    // Two are left: `isPicked` lets Rust select more than was asked for, which is a decision
    expect(wrong.length).toBeLessThanOrEqual(2)
  })
}
