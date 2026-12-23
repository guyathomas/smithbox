/** Typing, leaving, answers and changes from outside in any order: what was typed is applied or told to be lost. */
import { tick } from 'svelte'
import { afterAll, beforeAll, expect, test } from 'vitest'
import { finishEdits } from '$lib/kit'
import type { CodeEdit, CommitResult, EditStatus } from '../types'
import { open, openBox, type Target } from './drive'

const RUNS = 80

/** The same numbers for the same seed. */
function numbers(seed: number) {
  let at = seed * 7919
  return (below: number) => {
    at = (at * 1664525 + 1013904223) >>> 0
    return Math.floor((at / 2 ** 32) * below)
  }
}

/** What is typed, each time something else, so that it can be found again. */
const typedIn = (text: string) => text.match(/t\d+;/g) ?? []

// A refusal that nobody is left to show goes to the window
const heard = (event: PromiseRejectionEvent) => event.preventDefault()
beforeAll(() => window.addEventListener('unhandledrejection', heard))
afterAll(() => window.removeEventListener('unhandledrejection', heard))

const runs = Array.from({ length: RUNS }, (_, at) => at + 1)

test('in a script editor', async () => {
  for (const seed of runs) {
    const pick = numbers(seed)
    const docs = [0, 1].map((id) => ({ key: String(id), text: `${id}\n`, version: 1, target: { id } }))
    let shown = 0
    let status: EditStatus | undefined
    const typed = new Map<string, number>()
    /** Sent to the other one. */
    const misplaced: string[] = []
    const kept = new Set<string>()
    const answers: (() => void)[] = []

    /** As Rust does it: judged when it is asked, answered later. */
    function oncommit({ text, target: { id }, version }: CodeEdit<Target>) {
      misplaced.push(...typedIn(text).filter((word) => typed.get(word) !== id))
      const doc = docs[id]!
      let result: CommitResult = { state: 'refused', message: 'No' }
      if ((version === null || version === doc.version) && pick(4)) {
        const next = doc.version + 1
        docs[id] = { ...doc, text: pick(3) ? text : `${text}~`, version: next }
        for (const word of typedIn(text)) kept.add(word)
        result = { state: 'applied', version: next }
      }
      return new Promise<CommitResult>((resolve) => answers.push(() => resolve(result)))
    }

    const page = await open({
      doc: docs[0]!,
      oncommit,
      onstatus: (now) => (status = now),
      ondiscard: ({ text }) => typedIn(text).forEach((word) => kept.add(word)),
    })
    const elsewhere = page.screen.container.querySelector('button')!
    const show = () => page.set({ doc: docs[shown]! })
    const steps = [
      () => {
        const word = `t${typed.size};`
        typed.set(word, shown)
        page.view().focus()
        page.view().dispatch({ changes: { from: 0, insert: word }, userEvent: 'input.type' })
      },
      () => elsewhere.focus(),
      () => void page.handle().flush(),
      () => answers.shift()?.(),
      show,
      () => {
        const doc = docs[shown]!
        docs[shown] = { ...doc, text: `${doc.text}+`, version: doc.version + 1 }
      },
      () => {
        shown = 1 - shown
        return show()
      },
    ]
    for (let step = 0; step < 20; step++) {
      // Half of them are typing
      await steps[Math.max(0, pick(14) - 7)]!()
      await tick()
    }
    if (pick(2)) {
      elsewhere.focus()
      while (answers.length) answers.shift()!()
      await new Promise((resolve) => setTimeout(resolve))
      await show()
      // The text of Rust, or one that is said to be refused
      const same = page.view().state.doc.toString() === docs[shown]!.text
      expect(!status?.pending, `seed ${seed}`).toBe(same)
      expect(!status?.refused, `seed ${seed}`).toBe(same)
    }
    await page.set({ mounted: false })
    while (answers.length) answers.shift()!()
    await new Promise((resolve) => setTimeout(resolve))
    expect(
      [...typed.keys()].filter((word) => !kept.has(word)),
      `seed ${seed}`,
    ).toEqual([])
    expect(misplaced, `seed ${seed}`).toEqual([])
    await page.screen.unmount()
  }
}, 60_000)

test('in a text box', async () => {
  for (const seed of runs) {
    const pick = numbers(seed)
    const values = ['a\n', 'b\n']
    /** The page keeps every key. */
    const live = pick(2) === 0
    let shown = 0
    const typed = new Map<string, number>()
    /** Sent to the other one. */
    const misplaced: string[] = []
    const sent = new Set<string>()
    const answers: (() => void)[] = []
    const mine = (text: string, { id }: Target) => {
      misplaced.push(...typedIn(text).filter((word) => typed.get(word) !== id))
    }

    function oncommit(text: string, target: Target) {
      mine(text, target)
      typedIn(text).forEach((word) => sent.add(word))
      const refused = pick(4) === 0
      if (!refused) values[target.id] = text
      return new Promise<void>((resolve, reject) => answers.push(() => (refused ? reject(new Error('No')) : resolve())))
    }

    const show = () => page.set({ value: values[shown]!, target: { id: shown } })
    const page = await openBox({
      value: values[0]!,
      target: { id: 0 },
      oncommit,
      oninput(text, target) {
        mine(text, target)
        if (!live) return
        values[target.id] = text
        void show()
      },
    })
    const elsewhere = page.screen.container.querySelector('button')!
    /** What is typed belongs to what was shown when typing began. */
    let owner: number | undefined
    const steps = [
      () => {
        const word = `t${typed.size};`
        typed.set(word, (owner ??= shown))
        page.view().focus()
        page.view().dispatch({ changes: { from: 0, insert: word }, userEvent: 'input.type' })
      },
      () => {
        elsewhere.focus()
        owner = undefined
      },
      () => {
        finishEdits()
        owner = undefined
      },
      () => answers.shift()?.(),
      show,
      () => {
        shown = 1 - shown
        return show()
      },
    ]
    for (let step = 0; step < 20; step++) {
      await steps[Math.max(0, pick(12) - 6)]!()
      await tick()
    }
    await page.set({ mounted: false })
    while (answers.length) answers.shift()!()
    await new Promise((resolve) => setTimeout(resolve))
    expect(
      [...typed.keys()].filter((word) => !sent.has(word)),
      `seed ${seed}`,
    ).toEqual([])
    expect(misplaced, `seed ${seed}`).toEqual([])
    await page.screen.unmount()
  }
}, 60_000)
