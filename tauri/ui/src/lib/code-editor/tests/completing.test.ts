/** The list of suggestions, with real keys. */
import { expect, test, vi } from 'vitest'
import { cdp } from 'vitest/browser'
import { lua } from '..'
import type { CompletionContext, CompletionItem } from '../types'
import { doc, keys, later, open } from './drive'

const ctrl = (key: string) => `{ControlOrMeta>}${key}{/ControlOrMeta}`
const items = (...labels: string[]): CompletionItem[] => labels.map((label) => ({ label, kind: 'function' }))

async function openList(text: string, props: Parameters<typeof open>[0] = {}) {
  const complete = vi.fn(props.complete ?? (() => []))
  const page = await open({ language: lua, doc: doc(text), ...props, complete })
  const { container } = page.screen
  const rows = () => [...container.querySelectorAll('[role=option]')].map((row) => row.textContent.trim())
  const chosen = () => container.querySelector('[role=option][aria-selected=true]')?.textContent.trim()
  const asked = (nth = -1) => complete.mock.calls.at(nth)![0] as CompletionContext
  return { ...page, complete, rows, chosen, asked }
}

test('it opens from the second letter, and the host is asked once for a word', async () => {
  const { click, rows, chosen, complete, asked, shown } = await openList('', {
    complete: () => items('GetDist', 'GetRand', 'gem', 'Other'),
  })
  await click(0)
  await keys('g')
  expect(rows()).toEqual([])
  await keys('e')
  expect(rows().slice(0, 5)).toEqual(['gem', 'getfenv', 'getmetatable', 'GetDist', 'GetRand'])
  expect(asked()).toMatchObject({ prefix: 'ge', start: 0, end: 2, separator: null, forced: false, inString: false })
  await keys('tr')
  expect(rows()).toContain('GetRand')
  expect(rows()).not.toContain('gem')
  expect(complete).toHaveBeenCalledOnce()
  // Back over what opened it, the same answer still counts
  await keys('{Backspace}{Backspace}')
  expect(rows()).toContain('GetDist')
  expect(complete).toHaveBeenCalledOnce()
  // The one that was chosen stays chosen
  expect(chosen()).toBe('GetRand')
  await keys(' gg')
  expect(complete).toHaveBeenCalledTimes(2)
  expect(shown()).toBe('ge gg|')
})

test('Tab and Enter take the whole word, and one undo gives it back', async () => {
  const { click, shown, chosen, screen } = await openList('x = Gt()', { complete: () => items('GetDist', 'Got') })
  await click(5)
  await keys('e')
  expect(chosen()).toBe('GetDist')
  await keys('{Tab}')
  expect(shown()).toBe('x = GetDist|()')
  await expect.element(screen.getByRole('listbox')).not.toBeInTheDocument()
  await keys(ctrl('z'))
  expect(shown()).toBe('x = <<Get>>()')
  await keys(ctrl('z'))
  expect(shown()).toBe('x = G|t()')
  await keys('e{Enter}')
  expect(shown()).toBe('x = GetDist|()')
  await keys('{Enter}')
  expect(shown()).toBe('x = GetDist\n|()')
})

test('the keys of the list', async () => {
  const many = items(...Array.from({ length: 25 }, (_, at) => `aa${String(at).padStart(2, '0')}`))
  const { click, rows, chosen, shown, text } = await openList('b\n', { complete: () => many, language: null })
  await click(2)
  await keys('aa')
  expect(rows()).toHaveLength(25)
  const go = async (key: string) => {
    await keys(key)
    return chosen()
  }
  expect(await go('{ArrowDown}')).toBe('aa01')
  expect(await go('{ArrowUp}{ArrowUp}')).toBe('aa24')
  expect(await go('{ArrowDown}')).toBe('aa00')
  expect(await go('{PageDown}')).toBe('aa09')
  expect(await go('{PageDown}{PageDown}{PageDown}')).toBe('aa24')
  expect(await go('{PageUp}')).toBe('aa15')
  const active = text.element().getAttribute('aria-activedescendant')!
  expect(document.getElementById(active)!.textContent.trim()).toBe('aa15')
  // Escape closes only the list, and the word stays without one until it is typed on
  await keys('{Escape}')
  expect(rows()).toEqual([])
  await expect.element(text).toHaveFocus()
  expect(text.element().hasAttribute('aria-activedescendant')).toBe(false)
  await keys('{ArrowUp}{ArrowDown}')
  expect(shown()).toBe('b\naa|')
  await keys('0')
  expect(rows()).toHaveLength(10)
  // Going out of the word closes it
  await keys('{Home}')
  expect(rows()).toEqual([])
})

test('what comes late joins without taking the choice away', async () => {
  const answer = later<CompletionItem[]>()
  const { click, rows, chosen, shown } = await openList('beta bell\n', {
    complete: () => answer.promise,
    language: null,
  })
  await click(10)
  await keys('be')
  expect(rows()).toEqual(['bell', 'beta'])
  await keys('{ArrowDown}')
  answer.give(items('Be', 'beast'))
  await expect.poll(rows).toEqual(['beast', 'bell', 'beta', 'Be'])
  expect(chosen()).toBe('beta')
  await keys('{Enter}')
  expect(shown()).toBe('beta bell\nbeta|')
})

test('an answer for a word that was left is given up', async () => {
  const signals: AbortSignal[] = []
  const answers = [later<CompletionItem[]>(), later<CompletionItem[]>()]
  const { click, rows, shown } = await openList('', {
    complete: (_context, signal) => answers[signals.push(signal) - 1]!.promise,
    language: null,
  })
  await click(0)
  await keys('ab ')
  expect(signals.map(({ aborted }) => aborted)).toEqual([true])
  await keys('cd')
  answers[0]!.give(items('abc'))
  answers[1]!.give(items('cde'))
  await expect.poll(rows).toEqual(['cde'])
  await keys('{Escape}{Enter}')
  expect(shown()).toBe('ab cd\n|')
  expect(signals.map(({ aborted }) => aborted)).toEqual([true, true])
})

test('after a separator at once, with the names seen there', async () => {
  const { click, rows, asked } = await openList('ai:Go() ai:Stop() env.x1 = 1 ai:Go()\n', {
    complete: ({ receiver }) => (receiver === 'ai' ? items('Attack') : []),
  })
  await click(37)
  await keys('ai:')
  expect(asked()).toMatchObject({ separator: ':', receiver: 'ai', prefix: '' })
  expect(rows()).toEqual(['Go', 'Stop', 'Attack'])
  await keys('S')
  expect(rows()).toEqual(['Stop'])
  await keys('{Escape}{Backspace}{Backspace}{Backspace}{Backspace}1.')
  expect(rows()).toEqual([])
  await keys('{Backspace}{Backspace}a..')
  expect(rows()).toEqual([])
})

test('in strings and comments only the names of the host', async () => {
  const { click, rows, asked, shown } = await openList('', {
    complete: ({ inString }) => (inString ? items('act_01') : []),
  })
  await click(0)
  await keys('f("')
  expect(asked()).toMatchObject({ inString: true, prefix: '' })
  expect(rows()).toEqual(['act_01'])
  await keys('{Enter}')
  expect(shown()).toBe('f("act_01|')
  await keys('"')
  expect(rows()).toEqual([])
  await keys(') -- fo')
  expect(asked()).toMatchObject({ inComment: true })
  expect(rows()).toEqual([])
  // By hand the words of the text too
  await keys('{Control>} {/Control}')
  expect(rows()).toContain('for')
})

test('by hand it shows everything, also without a letter', async () => {
  const { click, rows, asked, shown } = await openList('alpha beta\n', { language: null })
  await click(11)
  await keys('{Control>} {/Control}')
  expect(asked()).toMatchObject({ forced: true, prefix: '' })
  expect(rows()).toEqual(['beta', 'alpha'])
  await keys('{Escape}alpha')
  // Alone and typed out already
  expect(rows()).toEqual([])
  await keys('{Control>} {/Control}')
  expect(rows()).toEqual(['alpha'])
  expect(shown()).toBe('alpha beta\nalpha|')
})

test('an input method opens it for what it typed, not when that is given up', async () => {
  const compose = (text: string) =>
    cdp().send('Input.imeSetComposition', { text, selectionStart: text.length, selectionEnd: text.length })
  const { click, rows, shown } = await openList('alpha alp', { language: null })
  await click(9)
  await keys('{End}')
  await compose('h')
  await compose('')
  await new Promise((resolve) => setTimeout(resolve, 50))
  expect(shown()).toBe('alpha alp|')
  expect(rows()).toEqual([])
  await compose('h')
  await cdp().send('Input.insertText', { text: 'h' })
  await expect.poll(rows).toEqual(['alpha'])
  expect(shown()).toBe('alpha alph|')
})

test('a click takes one, and the keyboard stays', async () => {
  const { click, screen, text, shown, oncommit } = await openList('', { complete: () => items('one', 'only') })
  await click(0)
  await keys('on')
  await screen.getByRole('option', { name: 'only' }).click()
  expect(shown()).toBe('only|')
  await expect.element(text).toHaveFocus()
  expect(oncommit).not.toHaveBeenCalled()
})

test('leaving, clicking and pasting close it', async () => {
  const { click, rows, other } = await openList('x\n', { complete: () => items('one'), language: null })
  await click(2)
  await keys('on')
  expect(rows()).toEqual(['one'])
  await click(0)
  expect(rows()).toEqual([])
  await click(4)
  await keys('{Backspace}n')
  expect(rows()).toEqual(['one'])
  await other()
  expect(rows()).toEqual([])
})

test('a host that fails tells the window, and the rest is offered', async () => {
  const heard = vi.fn((event: PromiseRejectionEvent) => event.preventDefault())
  window.addEventListener('unhandledrejection', heard)
  const { click, rows } = await openList('beta\n', {
    complete: () => {
      throw new Error('broken')
    },
    language: null,
  })
  await click(5)
  await keys('be')
  expect(rows()).toEqual(['beta'])
  await expect.poll(() => heard.mock.calls.length).toBe(1)
  window.removeEventListener('unhandledrejection', heard)
})
