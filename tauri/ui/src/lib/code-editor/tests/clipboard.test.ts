/**
 * Cutting, copying and pasting. All of it is in this file: the files run at the same time, but the browser has only one
 * clipboard.
 */
import { expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { mockBackend } from '$lib/api/mock'
import { doc, keys, later, open, openBox } from './drive'

const ctrl = (key: string) => `{ControlOrMeta>}${key}{/ControlOrMeta}`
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

test('a denied menu cut waits for the system before deleting the selection', async () => {
  const answer = later<null>()
  const writes: string[] = []
  mockBackend({
    'settings/get': () => ({}) as never,
    'platform/write-clipboard': (text) => {
      writes.push(text)
      return answer.promise
    },
  })
  const { click, screen, shown } = await open()
  await click(1, { clickCount: 2 })
  await click(5, { button: 'right' })
  const command = vi.spyOn(document, 'execCommand').mockReturnValue(false)
  try {
    await screen.getByRole('menuitem', { name: /^CODE_Menu_Cut/ }).click()
  } finally {
    command.mockRestore()
  }
  await expect.poll(() => writes).toEqual(['one'])
  expect(shown()).toBe('<<one>>\ntwo')
  answer.give(null)
  await expect.poll(shown).toBe('|\ntwo')
  await keys(ctrl('z'))
  expect(shown()).toBe('<<one>>\ntwo')
})

test('clipboard events without browser data use the system and retain whole lines', async () => {
  let clipboard = ''
  mockBackend({
    'settings/get': () => ({}) as never,
    'platform/read-clipboard': () => clipboard,
    'platform/write-clipboard': (text) => {
      clipboard = text
      return null
    },
  })
  const { click, shown, view, set } = await open()
  const send = (type: string) =>
    view().contentDOM.dispatchEvent(new ClipboardEvent(type, { bubbles: true, cancelable: true }))
  await click(1)
  expect(send('cut')).toBe(false)
  await expect.poll(shown).toBe('t|wo')
  expect(clipboard).toBe('one\n')
  expect(send('paste')).toBe(false)
  await expect.poll(shown).toBe('one\nt|wo')
  await set({ readonly: true })
  expect(send('cut')).toBe(false)
  await expect.poll(() => clipboard).toBe('two\n')
  await rested()
  expect(shown()).toBe('one\nt|wo')
})

test('failed cuts and late clipboard replies leave the current selection alone', async () => {
  let write = later<null>()
  const read = later<string>()
  const { calls } = mockBackend({
    'settings/get': () => ({}) as never,
    'platform/read-clipboard': () => read.promise,
    'platform/write-clipboard': () => write.promise,
  })
  const { click, view, shown, set } = await open()
  const send = (type: string) =>
    view().contentDOM.dispatchEvent(new ClipboardEvent(type, { bubbles: true, cancelable: true }))
  await click(1)
  send('cut')
  await expect.poll(() => calls.filter(({ name }) => name === 'platform/write-clipboard')).toHaveLength(1)
  write.fail(new Error('Clipboard busy'))
  await rested()
  expect(shown()).toBe('o|ne\ntwo')
  write = later()
  send('cut')
  send('paste')
  await expect.poll(() => calls.filter(({ name }) => name === 'platform/write-clipboard')).toHaveLength(2)
  await expect.poll(() => calls.filter(({ name }) => name === 'platform/read-clipboard')).toHaveLength(1)
  await click(5)
  write.give(null)
  read.give('moved')
  await rested()
  expect(shown()).toBe('one\nt|wo')

  // A cut requested in read-only mode is still only a copy if editing
  // becomes possible before the clipboard answers.
  await set({ readonly: true })
  write = later()
  send('cut')
  await expect.poll(() => calls.filter(({ name }) => name === 'platform/write-clipboard')).toHaveLength(3)
  await set({ readonly: false })
  write.give(null)
  await rested()
  expect(shown()).toBe('one\nt|wo')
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
