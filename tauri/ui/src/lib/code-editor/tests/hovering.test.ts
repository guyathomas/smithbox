/** Descriptions, links and the menu, with a real mouse. */
import { expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { finishEdits } from '$lib/kit'
import { lua } from '..'
import type { HoverDoc, Word } from '../types'
import { doc, keys, later, open } from './drive'

const rested = () => new Promise((resolve) => setTimeout(resolve, 450))

test('what the mouse rests on is described', async () => {
  const hover = vi.fn((word: Word): HoverDoc | null => (word.text === 'b' ? null : { signature: `f ${word.text}` }))
  const page = await open({ doc: doc('foo + "a b" -- foo\nb 12'), language: lua, hover })
  const tip = page.screen.getByRole('tooltip')
  await page.hover(1)
  await expect.element(tip).toHaveTextContent('f foo')
  expect(hover.mock.calls[0]![0]).toMatchObject({ text: 'foo', isWord: true, from: { line: 0, column: 0 } })
  // Within the word it isn't asked again
  await page.hover(2)
  await rested()
  expect(hover).toHaveBeenCalledOnce()
  // The whole string
  await page.hover(9)
  await expect.element(tip).toHaveTextContent('f "a b"')
  // Not signs and not comments, and nothing for null
  await page.hover(4)
  await expect.element(tip).not.toBeInTheDocument()
  await page.hover(16)
  await rested()
  await page.hover(19)
  await rested()
  expect(hover).toHaveBeenCalledTimes(3)
  await expect.element(tip).not.toBeInTheDocument()
  await page.hover(22)
  await expect.element(tip).toHaveTextContent('f 12')
  // The mouse can go into it, and typing takes it away
  await userEvent.hover(tip)
  await rested()
  await expect.element(tip).toBeVisible()
  await page.click(0)
  await expect.element(tip).not.toBeInTheDocument()
})

test('a slow description is given up when the mouse has gone on', async () => {
  const answers = [later<HoverDoc>(), later<HoverDoc>()]
  const signals: AbortSignal[] = []
  const page = await open({ hover: (_word, signal) => answers[signals.push(signal) - 1]!.promise })
  const tip = page.screen.getByRole('tooltip')
  await page.hover(1)
  await expect.poll(() => signals.length).toBe(1)
  await page.hover(5)
  expect(signals[0]!.aborted).toBe(true)
  await expect.poll(() => signals.length).toBe(2)
  answers[0]!.give({ signature: 'first' })
  answers[1]!.give({
    description: 'One\nand on\n\nTwo',
    params: [{ name: 'x', format: 'int', optional: true, description: 'Where' }],
    returns: 'nothing',
    notes: ['Beware'],
    unverified: true,
  })
  await expect
    .element(tip)
    .toHaveTextContent(
      'One and onTwo CODE_Hover_Parameters x int, CODE_Hover_Optional Where Returns: nothing Beware CODE_Hover_Unverified',
    )
})

test('markers say what is wrong at once, also beside the line', async () => {
  const markers = {
    version: 1,
    items: [
      { line: 0, column: 0, severity: 'warning' as const, message: 'Odd' },
      { line: 1, column: 3, severity: 'error' as const, message: 'Open' },
    ],
  }
  const page = await open({ markers })
  const tip = page.screen.getByRole('tooltip')
  await page.hover(1)
  await expect.element(tip).toHaveTextContent('Odd')
  await page.hover(5)
  await expect.element(tip).not.toBeInTheDocument()
  const number = (line: string) =>
    page.screen.container.querySelector(`.cm-lineNumbers .cm-gutterElement:nth-child(${line})`)!
  await userEvent.hover(number('3'))
  await expect.element(tip).toHaveTextContent('Open')
  await userEvent.hover(page.screen.container.querySelector('.code-marker-end')!)
  await expect.element(tip).toHaveTextContent('Open')
})

test('Ctrl+click follows a word, and the caret goes there', async () => {
  const opened = vi.fn()
  const lines = vi.fn()
  const page = await open({
    doc: doc('foo bar\nfoo'),
    link: { test: ({ text }) => text === 'foo', open: (word) => opened(word.text, word.from) },
    oncaretline: ({ line, by }) => lines(line, by),
  })
  const marked = () => page.screen.container.querySelector('.code-link')?.textContent
  await page.hover(1)
  expect(marked()).toBeUndefined()
  // The key counts too while the mouse rests
  await keys('{ControlOrMeta>}')
  expect(marked()).toBe('foo')
  await keys('{/ControlOrMeta}')
  expect(marked()).toBeUndefined()
  await page.click(9, { modifiers: ['ControlOrMeta'] })
  expect(opened).toHaveBeenCalledExactlyOnceWith('foo', { line: 1, column: 0 })
  expect(page.shown()).toBe('foo bar\nf|oo')
  expect(lines).toHaveBeenLastCalledWith(1, 'link')
  // Elsewhere it is a click like any other
  await page.click(5, { modifiers: ['ControlOrMeta'] })
  expect(opened).toHaveBeenCalledOnce()
  expect(page.shown()).toBe('foo b|ar\nfoo')
})

test('the menu: what the host adds, what can’t be used now, and the keyboard after it', async () => {
  const chosen = vi.fn()
  const menu = vi.fn((word: Word | null) => [{ label: `Open ${word?.text}`, onselect: chosen }])
  const { click, screen, text, shown, oncommit } = await open({ menu, language: lua, doc: doc('one two') })
  const entry = (name: RegExp) => screen.getByRole('menuitem', { name })
  await click(1)
  await click(5, { button: 'right' })
  expect(menu).toHaveBeenLastCalledWith(expect.objectContaining({ text: 'two' }))
  // The caret stays
  expect(shown()).toBe('o|ne two')
  await expect.element(entry(/CODE_Menu_Undo/)).toHaveAttribute('aria-disabled', 'true')
  await expect.element(entry(/CODE_Menu_Go_To_Bracket/)).toHaveAttribute('aria-disabled', 'true')
  await entry(/Open two/).click()
  expect(chosen).toHaveBeenCalledOnce()
  await expect.element(text).toHaveFocus()
  await keys('x')
  await click(5, { button: 'right' })
  await entry(/CODE_Menu_Undo/).click()
  expect(shown()).toBe('o|ne two')
  await click(5, { button: 'right' })
  await entry(/CODE_Menu_Select_All/).click()
  expect(shown()).toBe('<<one two>>')
  await click(5, { button: 'right' })
  await entry(/CODE_Menu_Toggle_Comment/).click()
  expect(shown()).toBe('<<-- one two>>')
  await click(5, { button: 'right' })
  await entry(/CODE_Menu_Find/).click()
  await expect.element(screen.getByRole('textbox', { name: 'CODE_Find_Hint' })).toHaveFocus()
  // All of it inside
  expect(oncommit).not.toHaveBeenCalled()
})

test('Escape and a press in the text close the menu', async () => {
  const onkey = vi.fn()
  const { click, screen, text, shown, oncommit, other } = await open({ onkey })
  await click(1)
  await keys('x')
  await click(5, { button: 'right' })
  onkey.mockClear()
  await keys('{Escape}')
  await expect.element(screen.getByRole('menu')).not.toBeInTheDocument()
  await expect.element(text).toHaveFocus()
  expect(onkey).not.toHaveBeenCalled()
  await click(5, { button: 'right' })
  await click(0)
  await expect.element(screen.getByRole('menu')).not.toBeInTheDocument()
  expect(shown()).toBe('|oxne\ntwo')
  expect(oncommit).not.toHaveBeenCalled()
  // A press elsewhere leaves the editor
  await click(5, { button: 'right' })
  await other()
  await expect.element(screen.getByRole('menu')).not.toBeInTheDocument()
  expect(oncommit).toHaveBeenCalledOnce()
})

test('Shift+F10 opens the menu at the caret without a native context menu event', async () => {
  const { click, screen, shown, text } = await open({
    doc: doc('one two'),
    menu: (word) => [{ label: `Open ${word?.text}`, onselect: () => {} }],
  })
  await click(5)
  const key = new KeyboardEvent('keydown', { key: 'F10', shiftKey: true, bubbles: true, cancelable: true })
  expect(text.element().dispatchEvent(key)).toBe(false)
  await expect.element(screen.getByRole('menuitem', { name: 'Open two' })).toBeVisible()
  await keys('{Escape}')
  await expect.element(text).toHaveFocus()
  expect(shown()).toBe('one t|wo')
})

test('a menu closes when another text is shown', async () => {
  const { click, screen, set, text } = await open({ doc: doc('a\n  b\nc') })
  await click(3, { button: 'right' })
  await expect.element(screen.getByRole('menu')).toBeVisible()
  await set({ doc: doc('z', 1, 'b') })
  await expect.element(screen.getByRole('menu')).not.toBeInTheDocument()
  await expect.element(text).toHaveFocus()
})

test('a menu in a read-only text has only what can be used', async () => {
  const { click, screen } = await open({ readonly: true, language: lua })
  await click(1, { button: 'right' })
  const names = screen
    .getByRole('menuitem')
    .elements()
    .map((entry) => entry.textContent.trim().replace(/CODE_Menu_(\w+?)\s*((?:Ctrl|Cmd).*)?$/, '$1'))
  expect(names).toEqual(['Copy', 'Select_All', 'Find', 'Go_To_Bracket', 'Fold', 'Unfold', 'Fold_All', 'Unfold_All'])
})

test('nothing over the text is taken for leaving when everything is saved', async () => {
  const { click, screen, oncommit, text } = await open()
  await click(1)
  await keys('x')
  await click(1, { button: 'right' })
  finishEdits()
  expect(oncommit).toHaveBeenCalledOnce()
  await expect.element(screen.getByRole('menu')).toBeVisible()
  await keys('{Escape}')
  await expect.element(text).toHaveFocus()
})
