/** Typing, leaving, answers and changes from outside in any order: what was typed is applied or told to be lost. */
import { tick } from 'svelte'
import { afterAll, beforeAll, expect, test, vi } from 'vitest'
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
    /** What changed each of them last. */
    const last: ('edit' | undefined)[] = []
    let shown = 0
    let status: EditStatus | undefined
    const typed = new Map<string, number>()
    /** Sent to the other one. */
    const misplaced: string[] = []
    const kept = new Set<string>()
    const answers: (() => void)[] = []

    /** As Rust does it: judged when it is asked, answered later. */
    function oncommit({ text, target: { id }, version, follows }: CodeEdit<Target>) {
      misplaced.push(...typedIn(text).filter((word) => typed.get(word) !== id))
      const doc = docs[id]!
      let result: CommitResult = { state: 'refused', message: 'No' }
      if ((version === doc.version || (follows && last[id] === 'edit')) && pick(4)) {
        const next = doc.version + 1
        docs[id] = { ...doc, text: pick(3) ? text : `${text}~`, version: next }
        last[id] = 'edit'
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
        last[shown] = undefined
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

test('in a script editor whose document nobody else changes', async () => {
  for (const seed of runs) {
    const pick = numbers(seed)
    const rewrites = seed % 2 === 0
    let doc = { key: 'a', text: 'zero\n', version: 1, target: { id: 0 } }
    let status: EditStatus | undefined
    let count = 0
    const conflicts: CodeEdit<Target>[] = []
    /** The documents and the answers on their way to the page. Each kind keeps its order, but either can come first. */
    const news: (() => unknown)[] = []
    const answers: (() => unknown)[] = []

    /** By the rule for `version` and `follows`. A `!` is what this language doesn't know. */
    function oncommit(edit: CodeEdit<Target>) {
      let result: CommitResult = { state: 'refused', message: 'No' }
      if (edit.version !== doc.version && !(edit.follows && doc.version > 1)) conflicts.push(edit)
      else if (!edit.text.includes('!')) {
        const text = rewrites ? edit.text.replace(/;(?! )/g, '; ') : edit.text
        doc = { ...doc, text, version: doc.version + 1 }
        const now = doc
        news.push(() => page.set({ doc: now }))
        result = { state: 'applied', version: doc.version }
      }
      return new Promise<CommitResult>((resolve) => answers.push(() => resolve(result)))
    }

    const ondiscard = vi.fn()
    const page = await open({ doc, oncommit, ondiscard, onstatus: (now) => (status = now) })
    const { view } = page
    const elsewhere = page.screen.container.querySelector('button')!
    const change = (from: number, to: number, insert: string) => {
      view().focus()
      view().dispatch({ changes: { from, to, insert }, userEvent: 'input.type' })
    }
    const correct = () => {
      const at = view().state.doc.toString().indexOf('!')
      if (at >= 0) change(at, at + 1, '')
    }
    const arrive = () => (pick(2) ? (news.shift() ?? answers.shift()) : (answers.shift() ?? news.shift()))?.()
    const steps = [
      () => change(0, 0, `t${count++};`),
      () => change(0, 0, `t${count++};`),
      () => change(0, 0, '!'),
      correct,
      () => elsewhere.focus(),
      () => elsewhere.focus(),
      () => void page.handle().flush(),
      arrive,
      arrive,
      arrive,
    ]
    const settle = async () => {
      elsewhere.focus()
      while (news.length || answers.length) {
        await arrive()
        await new Promise((resolve) => setTimeout(resolve))
      }
    }
    for (let step = 0; step < 25; step++) {
      await steps[pick(steps.length)]!()
      await tick()
    }
    await settle()
    // Only what this language doesn't know is refused, and it stays to be corrected
    const text = view().state.doc.toString()
    expect(!!status?.refused, `seed ${seed}`).toBe(text.includes('!'))
    while (view().state.doc.toString().includes('!')) correct()
    await settle()
    expect(view().state.doc.toString(), `seed ${seed}`).toBe(doc.text)
    expect(typedIn(doc.text), `seed ${seed}`).toHaveLength(count)
    expect(conflicts, `seed ${seed}`).toEqual([])
    expect(ondiscard, `seed ${seed}`).not.toHaveBeenCalled()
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
