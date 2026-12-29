/** The find bar, with real keys. */
import { expect, test, vi } from 'vitest'
import type { CompletionItem, EditStatus } from '../types'
import { doc, keys, later, open, replaceKeys } from './drive'

const ctrl = (key: string) => `{ControlOrMeta>}${key}{/ControlOrMeta}`
const shift = (key: string) => `{Shift>}${key}{/Shift}`

async function openFound(text: string, props: Parameters<typeof open>[0] = {}) {
  const page = await open({ doc: doc(text), ...props })
  const field = page.screen.getByRole('textbox', { name: 'CODE_Find_Hint' })
  const replacement = page.screen.getByRole('textbox', { name: 'CODE_Replace_Hint' })
  const press = (name: string) => page.screen.getByRole('button', { name, exact: true }).click()
  const status = () => expect.element(page.screen.getByRole('status'))
  const marks = () => [...page.screen.container.querySelectorAll('.code-match')].map((mark) => mark.textContent)
  return { ...page, field, replacement, press, status, marks }
}

test('the selection within a line is what is looked for', async () => {
  const { click, field, shown, marks } = await openFound('ab cd\ncd ab ab')
  await click(4, { clickCount: 2 })
  await keys(ctrl('f'))
  await expect.element(field).toHaveValue('cd')
  await expect.element(field).toHaveFocus()
  expect(marks()).toEqual(['cd', 'cd'])
  // Typed over, because it is selected
  await keys('ab')
  expect(shown()).toBe('ab cd\ncd <<ab>> ab')
  await keys('{Escape}')
  expect(marks()).toEqual([])
  // More than a line isn't
  await keys(ctrl('a') + ctrl('f'))
  await expect.element(field).toHaveValue('ab')
})

test('typing looks from where the search began, Enter goes on and around', async () => {
  const { click, field, shown, status } = await openFound('ab abc abcd')
  await click(3)
  await keys(ctrl('f') + 'abc')
  expect(shown()).toBe('ab <<abc>> abcd')
  await status().toHaveTextContent('1 of 2')
  await keys('d')
  expect(shown()).toBe('ab abc <<abcd>>')
  await keys('{Backspace}')
  expect(shown()).toBe('ab <<abc>> abcd')
  await keys('{Enter}')
  expect(shown()).toBe('ab abc <<abc>>d')
  await keys('{Enter}')
  expect(shown()).toBe('ab <<abc>> abcd')
  await keys(shift('{Enter}'))
  expect(shown()).toBe('ab abc <<abc>>d')
  // From there on, now
  await keys('{Backspace}')
  expect(shown()).toBe('ab abc <<ab>>cd')
  await expect.element(field).toHaveFocus()
  await keys('x')
  await status().toHaveTextContent('CODE_Find_Status_None')
  expect(shown()).toBe('ab abc <<ab>>cd')
})

test('F3 goes on without the bar, and opens it when nothing was looked for yet', async () => {
  const { click, field, shown, marks } = await openFound('ab ab ab')
  await click(1)
  await keys('{F3}')
  await expect.element(field).toHaveFocus()
  await keys('ab{Escape}')
  await expect.element(field).not.toBeInTheDocument()
  expect(shown()).toBe('ab <<ab>> ab')
  await keys('{F3}')
  expect(shown()).toBe('ab ab <<ab>>')
  await keys(shift('{F3}{F3}'))
  expect(shown()).toBe('<<ab>> ab ab')
  expect(marks()).toEqual([])
})

test('case, whole words and expressions', async () => {
  const { click, press, status, screen, field, shown } = await openFound('Ab ab abc')
  await click(0)
  await keys(ctrl('f') + 'ab')
  await status().toHaveTextContent('1 of 3')
  await press('CODE_Find_Match_Case_TT')
  await status().toHaveTextContent('1 of 2')
  expect(shown()).toBe('Ab <<ab>> abc')
  await press('CODE_Find_Whole_Word_TT')
  await status().toHaveTextContent('1 of 1')
  await expect
    .element(screen.getByRole('button', { name: 'CODE_Find_Whole_Word_TT' }))
    .toHaveAttribute('aria-pressed', 'true')
  await press('CODE_Find_Regex_TT')
  await field.fill('[ab]+')
  await status().toHaveTextContent('1 of 1')
  await field.fill('[ab')
  await status().toHaveTextContent('CODE_Find_Status_Invalid')
  await expect.element(field).toHaveAttribute('aria-invalid', 'true')
  await field.fill('b\\b')
  await press('CODE_Find_Whole_Word_TT')
  await status().toHaveTextContent('1 of 2')
  expect(shown()).toBe('A<<b>> ab abc')
})

test('an expression that takes too long is given up, and the next one works', async () => {
  const { click, press, status, field, shown } = await openFound(`${'a'.repeat(60)}!`)
  await click(0)
  await keys(ctrl('f'))
  await press('CODE_Find_Regex_TT')
  await field.fill('(a+)+$')
  await vi.waitFor(() => expect(field.element().getAttribute('aria-invalid')).toBe('true'), 10_000)
  await status().toHaveTextContent('CODE_Find_Status_Invalid')
  await field.fill('!')
  await status().toHaveTextContent('1 of 1')
  expect(shown()).toMatch(/<<!>>$/)
})

test.each([
  { platform: 'MacIntel', label: 'Cmd+Shift+H', modifiers: { metaKey: true, shiftKey: true } },
  { platform: 'Win32', label: 'Ctrl+H', modifiers: { ctrlKey: true } },
])('Replace in the menu, text and find bar on $platform', async ({ platform, label, modifiers }) => {
  const os = vi.spyOn(Navigator.prototype, 'platform', 'get').mockReturnValue(platform)
  try {
    const { click, field, replacement, screen, text } = await openFound('one two')
    await click(0, { button: 'right' })
    const replace = screen.getByRole('menuitem', { name: /^CODE_Menu_Replace/ })
    await expect.element(replace.getByText(label, { exact: true })).toBeVisible()
    await keys('{Escape}')
    await click(0)

    // A page test has no native Hide menu. Check that neither keyboard owner consumes Command+H.
    const handled = (target: Element, held: KeyboardEventInit) => {
      const event = new KeyboardEvent('keydown', {
        key: held.shiftKey ? 'H' : 'h',
        code: 'KeyH',
        keyCode: 72,
        bubbles: true,
        cancelable: true,
        ...held,
      })
      target.dispatchEvent(event)
      return event.defaultPrevented
    }
    expect(handled(text.element(), { metaKey: true })).toBe(false)
    await expect.element(field).not.toBeInTheDocument()
    expect(handled(text.element(), modifiers)).toBe(true)
    await expect.element(replacement).toBeVisible()
    await expect.element(field).toHaveFocus()
    await keys(ctrl('f'))
    await expect.element(replacement).not.toBeInTheDocument()
    expect(handled(field.element(), { metaKey: true })).toBe(false)
    await expect.element(replacement).not.toBeInTheDocument()
    expect(handled(field.element(), modifiers)).toBe(true)
    await expect.element(replacement).toBeVisible()
  } finally {
    os.mockRestore()
  }
})

test('replace goes on to the next, and everything is one step', async () => {
  const { click, press, status, replacement, shown, oncommit, other, field } = await openFound('ab ab\nab')
  await click(0)
  await keys(replaceKeys + 'ab')
  await replacement.fill('abc')
  expect(shown()).toBe('<<ab>> ab\nab')
  await press('CODE_Replace_One')
  expect(shown()).toBe('abc <<ab>>\nab')
  await keys('{Escape}' + ctrl('z'))
  expect(shown()).toBe('<<ab>> ab\nab')
  await keys(replaceKeys)
  await expect.element(replacement).toHaveValue('abc')
  await expect.element(field).toHaveFocus()
  await press('CODE_Replace_All')
  await status().toHaveTextContent('3 replaced')
  expect(shown().replace(/[|<>]/g, '')).toBe('abc abc\nabc')
  // Still in the editor all the time
  expect(oncommit).not.toHaveBeenCalled()
  await other()
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ text: 'abc abc\nabc' }))
  await click(0)
  await keys(ctrl('z'))
  expect(shown().replace(/[|<>]/g, '')).toBe('ab ab\nab')
})

test('replacing by an expression, one and all', async () => {
  const { click, press, status, replacement, field, shown } = await openFound('a1 b2 c3')
  await click(0)
  await keys(replaceKeys)
  await press('CODE_Find_Regex_TT')
  await field.fill('([a-z])(\\d)')
  await replacement.fill('$2${1}$$')
  await status().toHaveTextContent('1 of 3')
  await replacement.click()
  await keys('{Enter}')
  await expect.poll(shown).toBe('1a$ <<b2>> c3')
  await press('CODE_Replace_All')
  await status().toHaveTextContent('2 replaced')
  expect(shown().replace(/[|<>]/g, '')).toBe('1a$ 2b$ 3c$')
})

async function openForExpression(props: Parameters<typeof open>[0] = {}) {
  const page = await openFound('a1 a2\nb', {
    oncommit: () => Promise.resolve({ state: 'applied', version: 2 }),
    ...props,
  })
  await page.click(0)
  await keys(replaceKeys)
  await page.press('CODE_Find_Regex_TT')
  await page.field.fill('a\\d')
  await page.replacement.fill('Z')
  await page.status().toHaveTextContent('1 of 2')
  const button = (name: string) =>
    [...page.screen.container.querySelectorAll('button')].find((one) => one.textContent.trim() === name)!
  return { ...page, button, text: () => page.view().state.doc.toString() }
}

test('what an expression replaces after the editor was left is applied too', async () => {
  const states: EditStatus[] = []
  const { button, text, oncommit } = await openForExpression({ onstatus: (status) => states.push(status) })
  // Both before the worker can answer
  button('CODE_Replace_All').click()
  button('Other').focus()
  await vi.waitFor(() => expect(text()).toBe('Z Z\nb'))
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ text: 'Z Z\nb' }))
  await vi.waitFor(() => expect(states.at(-1)).toEqual({ focused: false, pending: false, sending: false }))
})

test('an expression replaces nothing in a text that has become read-only', async () => {
  for (const name of ['CODE_Replace_All', 'CODE_Replace_One']) {
    const { button, text, set, screen } = await openForExpression()
    button(name).click()
    await set({ readonly: true })
    await new Promise((resolve) => setTimeout(resolve, 200))
    expect(text()).toBe('a1 a2\nb')
    await screen.unmount()
  }
})

test('an answer after the bar was closed leaves the caret where it is', async () => {
  const { click, field, press, shown } = await openFound('one a1 two')
  await click(0)
  await keys(ctrl('f'))
  await press('CODE_Find_Regex_TT')
  const post = vi.spyOn(Worker.prototype, 'postMessage').mockImplementation(function (this: Worker, message: unknown) {
    const { id } = message as { id: number }
    const data = { id, state: 'done', from: Uint32Array.of(4), to: Uint32Array.of(6), replacements: [] }
    setTimeout(() => this.onmessage?.(new MessageEvent('message', { data })), 150)
  })
  await field.fill('a\\d')
  await keys('{Escape}{End}')
  await new Promise((resolve) => setTimeout(resolve, 250))
  post.mockRestore()
  expect(shown()).toBe('one a1 two|')
})

test('a search that can not be started is not one without matches', async () => {
  const { click, field, press, status } = await openFound('a1')
  await click(0)
  await keys(ctrl('f'))
  await press('CODE_Find_Regex_TT')
  const post = vi.spyOn(Worker.prototype, 'postMessage').mockImplementation(function (this: Worker) {
    setTimeout(() => this.onerror?.(new Event('error') as ErrorEvent))
  })
  await field.fill('a\\d')
  await status().toHaveTextContent('CODE_Find_Status_Invalid')
  await field.hover()
  await expect.poll(() => document.body.textContent).toContain('CODE_Find_Failed')
  post.mockRestore()
})

test('the list of suggestions gives way to the bar', async () => {
  const answer = later<CompletionItem[]>()
  const { click, screen, field } = await openFound('alpha\nal', { complete: () => answer.promise })
  const list = screen.getByRole('listbox')
  await click(8)
  await keys('{End}p')
  await expect.element(list).toBeVisible()
  await keys(ctrl('f'))
  await expect.element(field).toHaveFocus()
  await expect.element(list).not.toBeInTheDocument()
  // Also what the host gives only now
  answer.give([{ label: 'alps', kind: 'function' }])
  await new Promise((resolve) => setTimeout(resolve, 50))
  await expect.element(list).not.toBeInTheDocument()
})

test('it follows the text, and a text from outside', async () => {
  const { click, status, marks, shown, set } = await openFound('ab ab')
  await click(0)
  await keys(ctrl('f') + 'ab')
  await click(5)
  await keys(' ab')
  await status().toHaveTextContent('3 found')
  expect(marks()).toEqual(['ab', 'ab', 'ab'])
  await keys(ctrl('z'))
  await status().toHaveTextContent('2 found')
  expect(shown()).toBe('ab ab |')
  await set({ doc: doc('x ab', 1, 'b') })
  await status().toHaveTextContent('1 found')
})

test('Escape in the bar is not for a dialog around it, and puts the keyboard back', async () => {
  const heard = vi.fn()
  const { click, text, field } = await openFound('ab', { onkey: heard })
  await click(0)
  await keys(ctrl('f'))
  heard.mockClear()
  await keys('{Enter}{Escape}')
  await expect.element(text).toHaveFocus()
  await expect.element(field).not.toBeInTheDocument()
  expect(heard).not.toHaveBeenCalled()
})
