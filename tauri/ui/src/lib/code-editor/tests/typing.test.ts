/** Keys in a text: undo, several carets, moving, read-only. */
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { lua } from '..'
import { doc, keys, open, replaceKeys } from './drive'

const ctrl = (key: string) => `{ControlOrMeta>}${key}{/ControlOrMeta}`
const shift = (key: string) => `{Shift>}${key}{/Shift}`
const both = (key: string) => `{ControlOrMeta>}{Shift>}${key}{/Shift}{/ControlOrMeta}`

// How much time has passed between two keys counts for undo, and here that is none, however slow the machine is
beforeEach(() => void vi.useFakeTimers({ toFake: ['Date'] }))
afterEach(() => void vi.useRealTimers())

test('typing is undone by words', async () => {
  const { click, shown } = await open({ doc: doc('') })
  await click(0)
  await keys('local x = 1')
  const steps = []
  for (let step = 0; step < 5; step++) {
    steps.push(shown())
    await keys(ctrl('z'))
  }
  expect(steps).toEqual(['local x = 1|', 'local x = |', 'local x |', 'local |', '|'])
  await keys(ctrl('y'))
  await keys(both('Z'))
  expect(shown()).toBe('local x |')
})

test('Enter and Tab go with the word before, and what isn’t typed is a step of its own', async () => {
  const { click, shown } = await open({ doc: doc('\tq') })
  await click(2)
  await keys('a{Enter}b{Tab}c')
  expect(shown()).toBe('\tqa\n\tb\tc|')
  await keys(ctrl('z'))
  expect(shown()).toBe('\tqa\n\tb\t|')
  await keys(ctrl('z'))
  expect(shown()).toBe('\tqa\n\t|')
  await keys(ctrl('z'))
  expect(shown()).toBe('\tq|')
  // Backspace doesn't go with typing, nor with Delete
  await keys('xy{Backspace}{Backspace}')
  await keys('{ArrowLeft}{Delete}')
  await keys(ctrl('z'))
  expect(shown()).toBe('\t|q')
  await keys(ctrl('z'))
  expect(shown()).toBe('\tqxy|')
  await keys(ctrl('z'))
  expect(shown()).toBe('\tq|')
  await keys(ctrl('dd'))
  await keys(ctrl('z'))
  expect(shown()).toBe('\tq\n\tq|')
})

test('moving the caret and leaving end a step', async () => {
  const { click, shown, other } = await open({ doc: doc('') })
  await click(0)
  await keys('ab{ArrowLeft}{ArrowRight}c')
  await other()
  await click(0)
  await keys('{End}d')
  await keys(ctrl('z'))
  expect(shown()).toBe('abc|')
  await keys(ctrl('z'))
  expect(shown()).toBe('ab|')
  await keys(ctrl('z'))
  expect(shown()).toBe('|')
  // At the bottom the key does nothing else
  await keys(ctrl('z'))
  expect(shown()).toBe('|')
})

test('undo is still there after the text was applied and the editor was left', async () => {
  const { click, shown, other, set, oncommit } = await open({
    oncommit: () => Promise.resolve({ state: 'applied', version: 2 }),
  })
  await click(0)
  await keys('x')
  await other()
  await set({ doc: doc('xone\ntwo', 2) })
  await click(0)
  await keys(ctrl('z'))
  expect(shown()).toBe('|one\ntwo')
  await other()
  expect(oncommit).toHaveBeenCalledTimes(2)
})

test('Command with Option moves a single caret, whereas Option alone adds one', async () => {
  const { click, shown } = await open({ doc: doc('one two') })
  await click(0)
  await click(4, { modifiers: ['Alt', 'Meta'] })
  await keys('x')
  expect(shown()).toBe('one x|two')
  await click(0, { modifiers: ['Alt'] })
  await keys('y')
  expect(shown()).toBe('y|one xy|two')
})

test('every caret takes part', async () => {
  const { click, shown } = await open({ doc: doc('ab\nab\nab') })
  await click(1)
  await click(4, { modifiers: ['Alt'] })
  await click(7, { modifiers: ['Alt'] })
  await keys('x{Enter}')
  expect(shown()).toBe('ax\n|b\nax\n|b\nax\n|b')
  await keys(ctrl('z'))
  expect(shown()).toBe('a|b\na|b\na|b')
  await keys(ctrl('/'))
  await keys(shift('{ArrowRight}') + '{Backspace}')
  expect(shown()).toBe('a|\na|\na|')
  // A plain click leaves one
  await click(2)
  expect(shown()).toBe('a\n|a\na')
})

test('moving by words stops at the ends of lines, and goes past a word', async () => {
  const { click, shown } = await open({ doc: doc('local  x == 1\n  y') })
  await click(0)
  const stops = []
  for (let step = 0; step < 6; step++) {
    await keys(ctrl('{ArrowRight}'))
    stops.push(shown().indexOf('|'))
  }
  expect(stops).toEqual([5, 8, 11, 13, 14, 17])
  await keys(both('{ArrowLeft}'))
  expect(shown()).toBe('local  x == 1\n  <<y>>')
  await keys('{ArrowLeft}')
  expect(shown()).toBe('local  x == 1\n  |y')
  await keys('{Home}{Home}')
  expect(shown()).toBe('local  x == 1\n  |y')
  await keys(ctrl('{ArrowLeft}'))
  await keys(ctrl('{ArrowLeft}'))
  expect(shown()).toBe('local  x == 1|\n  y')
  await keys(ctrl('{Home}') + both('{End}'))
  expect(shown()).toBe('<<local  x == 1\n  y>>')
})

test('lines: duplicate, delete, comment', async () => {
  const { click, shown } = await open({ doc: doc('\ta\n\tb\nc'), language: lua })
  await click(1)
  await keys(ctrl('d'))
  expect(shown()).toBe('\ta\n\t|a\n\tb\nc')
  await keys(both('K'))
  expect(shown()).toBe('\ta\n\t|b\nc')
  await keys(shift('{ArrowDown}'))
  await keys(ctrl('/'))
  expect(shown()).toBe('\ta\n\t<<-- b\nc>>'.replace('\nc>>', '\n-- c>>').replace('\t<<-- b', '-- \t<<b'))
})

test('read-only: caret and selection work, changing does not', async () => {
  const { click, shown, text, screen } = await open({ readonly: true, language: lua })
  await click(1)
  await keys('x{Enter}{Tab}{Backspace}{Delete}')
  await keys(ctrl('d') + both('K') + ctrl('/') + ctrl('z') + ctrl('{Backspace}'))
  expect(shown()).toBe('o|ne\ntwo')
  await expect.element(text).toHaveFocus()
  await keys(shift('{ArrowRight}'))
  expect(shown()).toBe('o<<n>>e\ntwo')
  await keys(replaceKeys)
  await expect.element(screen.getByRole('textbox', { name: 'CODE_Find_Hint' })).toHaveFocus()
  await expect.element(screen.getByRole('textbox', { name: 'CODE_Replace_Hint' })).not.toBeInTheDocument()
})

test('keys with Alt go no page back, and scrolling leaves the caret', async () => {
  const { click, shown, view } = await open({ doc: doc('x\n'.repeat(100)) })
  await click(1)
  await keys('{Alt>}{ArrowLeft}{/Alt}')
  expect(shown().indexOf('|')).toBe(0)
  // Let CodeMirror reveal the caret after Alt+Left before asking it to scroll away.
  await new Promise<void>((done) => view().requestMeasure({ read: () => done() }))
  await keys(ctrl('{ArrowDown}{ArrowDown}{ArrowDown}'))
  await expect.poll(() => Math.round(view().scrollDOM.scrollTop / view().defaultLineHeight)).toBe(3)
  expect(shown().indexOf('|')).toBe(0)
})

test('a drop and a drag change nothing', async () => {
  const { click, shown, text } = await open()
  await click(0)
  await keys(shift('{End}'))
  const data = new DataTransfer()
  data.setData('text/plain', 'dropped')
  const drop = new DragEvent('drop', { dataTransfer: data, bubbles: true, cancelable: true })
  text.element().dispatchEvent(drop)
  expect(drop.defaultPrevented).toBe(true)
  expect(shown()).toBe('<<one>>\ntwo')
  await userEvent.click(text, { position: { x: 5, y: 8 } })
  expect(shown()).toContain('|')
})

test('a pause of more than a second and a half ends a step', async () => {
  const { click, shown } = await open({ doc: doc('') })
  await click(0)
  await keys('ab')
  vi.setSystemTime(Date.now() + 1500)
  await keys('c')
  vi.setSystemTime(Date.now() + 1501)
  await keys('d')
  await keys(ctrl('z'))
  expect(shown()).toBe('abc|')
  await keys(ctrl('z'))
  expect(shown()).toBe('|')
})
