/**
 * Cutting, copying and pasting. All of it is in this file: the files run at the same time, but the browser has only one
 * clipboard.
 */
import { expect, test } from 'vitest'
import { page } from 'vitest/browser'
import { mockBackend } from '$lib/api/mock'
import { doc, keys, later, open, openBox } from './drive'

const ctrl = (key: string) => `{Control>}${key}{/Control}`
const rested = () => new Promise((resolve) => setTimeout(resolve, 50))

test('cutting without a selection takes the lines, and pasting puts them back', async () => {
  const { click, shown } = await open({ doc: doc('one\ntwo\nthree') })
  await click(6)
  await keys(ctrl('x'))
  expect(shown()).toBe('one\nth|ree')
  await keys(ctrl('v'))
  expect(shown()).toBe('one\ntwo\nth|ree')
  await keys(ctrl('a') + ctrl('c') + '{ArrowRight}{Enter}' + ctrl('v'))
  expect(shown()).toBe('one\ntwo\nthree\none\ntwo\nthree|')
  await keys(ctrl('z'))
  expect(shown()).toBe('one\ntwo\nthree\n|')
})

test('a line that is copied takes its line break along', async () => {
  const { click, shown } = await open({ doc: doc('one\ntwo\nthree') })
  await click(1)
  await keys(ctrl('c'))
  await click(5, { clickCount: 3 })
  await keys(ctrl('v'))
  expect(shown()).toBe('one\none\n|three')
  // Without a selection it is put above the line
  await keys(`{ArrowRight}${ctrl('v')}`)
  expect(shown()).toBe('one\none\none\nt|hree')
})

test('text that only is the same as a line is pasted at the caret', async () => {
  const { click, shown } = await open({ doc: doc('one\ntwo') })
  await click(1)
  await keys(`${ctrl('c')}{Home}{Shift>}{ArrowDown}{/Shift}${ctrl('c')}`)
  await click(5)
  await keys(ctrl('v'))
  expect(shown()).toBe('one\ntone\n|wo')
})

test('cutting the last line leaves no empty one', async () => {
  const { click, shown } = await open({ doc: doc('one\ntwo\nthree') })
  await click(10)
  await keys(ctrl('x'))
  expect(shown()).toBe('one\ntw|o')
})

test('read-only: cutting copies, and nothing can be pasted', async () => {
  const { click, shown, set } = await open({ readonly: true })
  await click(1)
  await keys(ctrl('x') + ctrl('v'))
  expect(shown()).toBe('o|ne\ntwo')
  await set({ readonly: false })
  await keys(ctrl('v'))
  expect(shown()).toBe('one\no|ne\ntwo')
})

test('cut, copy and paste by the menu', async () => {
  let clipboard = ''
  mockBackend({ 'settings/get': () => ({}) as never, 'platform/read-clipboard': () => clipboard })
  const { click, screen, shown, text } = await open({ doc: doc('one two') })
  const entry = (name: RegExp) => screen.getByRole('menuitem', { name })
  await click(0, { clickCount: 2 })
  await click(5, { button: 'right' })
  await entry(/CODE_Menu_Cut/).click()
  expect(shown()).toBe('| two')
  await keys(ctrl('v'))
  expect(shown()).toBe('one| two')
  clipboard = 'a\r\nb'
  await click(5, { button: 'right' })
  await entry(/CODE_Menu_Paste/).click()
  await expect.poll(shown).toBe('onea\nb| two')
  await expect.element(text).toHaveFocus()
})

test('cutting the last line by the menu leaves no empty one either', async () => {
  const { click, shown, screen } = await open({ doc: doc('one\ntwo\nthree') })
  await click(10)
  await click(10, { button: 'right' })
  await screen.getByRole('menuitem', { name: /^CODE_Menu_Cut/ }).click()
  await expect.poll(shown).toBe('one\ntw|o')
})

test('a paste that the system answers late goes nowhere else', async () => {
  let answer = later<string>()
  mockBackend({ 'settings/get': () => ({}) as never, 'platform/read-clipboard': () => answer.promise })
  const entry = (name: RegExp) => page.getByRole('menuitem', { name })
  const script = await open()
  await script.click(0, { button: 'right' })
  await entry(/^CODE_Menu_Paste/).click()
  await script.other()
  await script.set({ doc: doc('other', 1, 'b') })
  answer.give('pasted')
  await rested()
  expect(script.view().state.doc.toString()).toBe('other')
  await script.screen.unmount()

  answer = later()
  const box = await openBox()
  await box.click(0, { button: 'right' })
  await entry(/^CODE_Menu_Paste/).click()
  await box.press('Other')
  // The same text, but another entry
  await box.set({ target: { id: 2 } })
  answer.give('pasted')
  await rested()
  expect(box.view().state.doc.toString()).toBe('one')
  expect(box.oncommit).not.toHaveBeenCalled()
})
