import { EditorView } from '@codemirror/view'
import { expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { ApplyEmevdCode, EmevdCodeText, EmevdCodeWords } from '../../../bindings/ed-emevd/tools'
import type { EmevdViewPanel } from '../../../bindings/ed-emevd/ui'
import { argumentAt, emevd, eventAt } from './language'
import Tool from './Tool.test.svelte'

setTexts({
  EMEVD_Code_Events: '{0} events',
  EMEVD_Code_Problem: 'Line {0}, column {1}: {2}',
  EMEVD_Code_Warning: 'Line {0}: {1}',
})

const none = { text: '', exact: false }
const panel: EmevdViewPanel = {
  version: 1,
  file: { file: 3, name: 'm10', read: true, problem: null },
  event: 20,
  lines: [],
  active: null,
  fileSearch: none,
  eventSearch: none,
  scriptSearch: none,
  canGoBack: false,
  copied: 0,
}
const code: EmevdCodeText = {
  version: 4,
  file: 3,
  name: 'm10',
  text: 'event 0 default:\n    Start(0, 5000, 71)\n\nevent 5000 restart:\n    Set(X0_4, On)\n    i9_9()\n',
  events: [
    { id: 0, event: 10 },
    { id: 5000, event: 20 },
  ],
  blocks: [
    [0, 10],
    [1, 11],
    [3, 20],
    [4, 21],
    [5, 22],
  ],
  inexact: null,
  warnings: [{ line: 5, column: 4, message: 'No label' }],
}
const words: EmevdCodeWords = {
  instructions: [
    { name: 'Start', key: 'i2000_0', signature: 'Start(Slot, Event, Value)', call: 1 },
    { name: null, key: 'i9_9', signature: 'i9_9()', call: null },
  ],
  values: [{ name: 'Onward', list: 'On or Off' }],
}

let project = 600
async function setup(more: MockHandlers = {}) {
  const mock = mockBackend({
    'emevd/view': () => panel,
    'emevd/code/text': () => code,
    'emevd/code/words': () => words,
    'emevd/code/select': () => null,
    'settings/get': () => ({}),
    ...more,
  })
  const page = await render(Tool, { which: 'code', project: ++project })
  const text = page.getByRole('textbox', { name: 'EMEVD_Window_Code' })
  await expect.element(text).toBeVisible()
  const editor = EditorView.findFromDOM(page.container.querySelector<HTMLElement>('.cm-editor')!)!
  return {
    page,
    text,
    editor,
    mock,
    sent: (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args),
    /** Clicks before a word, or its first letter. */
    async click(word: string, options: { modifiers?: ['ControlOrMeta'] } = {}) {
      const at = editor.state.doc.toString().indexOf(word)
      const box = editor.coordsForChar(at)!
      const { left, top } = editor.contentDOM.getBoundingClientRect()
      const position = { x: box.left - left + 2, y: (box.top + box.bottom) / 2 - top }
      await userEvent.click(editor.contentDOM, { position, ...options })
    },
  }
}

const caretLine = (editor: EditorView) => editor.state.doc.lineAt(editor.state.selection.main.head).number - 1

test('the parts of a line have their kinds', () => {
  const parts = (line: string) => {
    const found: string[] = []
    emevd.tokenize(line, 0, (start, end, kind) => found.push(`${kind} ${line.slice(start, end)}`))
    return found.join('|')
  }
  expect(parts('event 5 restart:  # said "so"')).toBe(
    'keyword event|number 5|keyword restart|operator :|comment # said "so"',
  )
  expect(parts('  else Set é(On, X0_4=.5f, -0xFf)')).toBe(
    'keyword else|function é|operator (|constant On|operator ,|builtin X0_4|operator =|number .5f|operator ,|' +
      'operator -|number 0xFf|operator )',
  )
  expect(parts('raw(1, 2, "01#, X0_4@0')).toBe(
    'keyword raw|operator (|number 1|operator ,|number 2|operator ,|string "01#, X0_4@0',
  )
})

test('a place in a script is known', () => {
  const lines = ['event 5 restart:', '  Set()', 'event x:', '  Set()', 'event -7:']
  const doc = { line: (at: number) => lines[at]! }
  expect([1, 3, 4].map((line) => eventAt(doc, line))).toEqual([5, undefined, -7])
  expect(argumentAt('  else Start(0, "a,b", 7)', 23)).toEqual({ name: 'Start', index: 2 })
  expect(argumentAt('  Start(0)', 3)).toBeUndefined()
})

test('what is typed is applied once the script is left', async () => {
  let shown = code
  const { page, text, editor, sent, click } = await setup({
    'emevd/code/text': () => shown,
    'emevd/code/apply': (args) => {
      shown = { ...code, version: 5, text: (args as ApplyEmevdCode).text }
      return { state: 'Applied', version: 5, problem: null, has_new_comments: true }
    },
    'emevd/code/write-comments': () => null,
  })
  await expect.element(page.getByText('2 events')).toBeVisible()
  await click('71)')
  await userEvent.keyboard('9')
  await expect.element(page.getByText('EMEVD_Code_Not_Applied', { exact: true })).toBeVisible()
  expect(sent('emevd/code/apply')).toEqual([])
  ;(document.activeElement as HTMLElement).blur()
  const typed = code.text.replace('71', '971')
  await vi.waitFor(() =>
    expect(sent('emevd/code/apply')).toEqual([{ view: 0, file: 3, text: typed, version: 4, follows: false }]),
  )
  await vi.waitFor(() => expect(sent('emevd/code/write-comments')).toHaveLength(1))
  await expect.element(page.getByText('EMEVD_Code_Not_Applied', { exact: true })).not.toBeInTheDocument()
  expect(editor.state.doc.toString()).toBe(typed)
  await expect.element(text).toBeVisible()
})

test('a wrong script stays and says where the mistake is', async () => {
  const problem = { line: 4, column: 8, message: 'Expected (' }
  const { page, editor, click } = await setup({
    'emevd/code/apply': () => ({ state: 'Refused', version: 4, problem, has_new_comments: false }),
  })
  await expect.element(page.getByRole('button', { name: 'Line 6: No label' })).toBeVisible()
  await click('71)')
  await userEvent.keyboard('x')
  ;(document.activeElement as HTMLElement).blur()
  const told = page.getByRole('button', { name: 'Line 5, column 9: Expected (' })
  await told.click()
  await vi.waitFor(() => expect(caretLine(editor)).toBe(4))
  expect(editor.hasFocus).toBe(true)
  expect(editor.state.doc.toString()).toContain('x71')
})

test('the script and the other panels point at the same place', async () => {
  let shown = panel
  const { editor, sent, click, mock } = await setup({ 'emevd/view': () => shown })
  // The selected event
  await vi.waitFor(() => expect(caretLine(editor)).toBe(3))
  await click('Start')
  await vi.waitFor(() => expect(sent('emevd/code/select')).toEqual([{ view: 0, block: 11 }]))
  await userEvent.keyboard('{ArrowDown}')
  // An empty line belongs to what is above it
  await userEvent.keyboard('{ArrowDown}{ArrowDown}')
  await vi.waitFor(() =>
    expect(sent('emevd/code/select').slice(1)).toEqual([
      { view: 0, block: 20 },
      { view: 0, block: 21 },
    ]),
  )
  // Another line is selected in another panel
  editor.contentDOM.blur()
  shown = { ...panel, version: 2, active: 22, lines: [22] }
  mock.emit({ kind: 'view-changed', project, editor: 'emevd', view: 0, change: 'Selection' })
  await vi.waitFor(() => expect(caretLine(editor)).toBe(5))
  expect(sent('emevd/code/select')).toHaveLength(3)
})

test('links, suggestions and explanations', async () => {
  const { page, sent, click, editor } = await setup({
    'emevd/code/follow': () => null,
    'emevd/code/hover': () => ({
      signature: 'X0_4: event parameter',
      description: 'Set by whatever starts it',
      params: [],
      notes: [],
      unverified: false,
    }),
  })
  await click('5000, 71', { modifiers: ['ControlOrMeta'] })
  await vi.waitFor(() => expect(sent('emevd/code/follow')).toEqual([{ view: 0, file: 3, id: 5000 }]))
  // The value that is passed is no event
  await click('71)', { modifiers: ['ControlOrMeta'] })
  expect(sent('emevd/code/follow')).toHaveLength(1)

  const box = editor.coordsForChar(code.text.indexOf('X0_4') + 1)!
  const { left, top } = editor.contentDOM.getBoundingClientRect()
  await userEvent.hover(editor.contentDOM, { position: { x: box.left - left, y: box.top - top + 4 } })
  await expect.element(page.getByText('Set by whatever starts it')).toBeVisible()
  expect(sent('emevd/code/hover')).toEqual([{ file: 3, line: '    Set(X0_4, On)', start: 8, end: 12, event: 5000 }])

  await click('On)')
  await userEvent.keyboard('{End}{ArrowLeft}w')
  await expect.element(page.getByRole('option', { name: /Onward/ })).toBeVisible()
})

test('a file that a script would change is only read', async () => {
  const { page, text } = await setup({ 'emevd/code/text': () => ({ ...code, inexact: '1 event would change' }) })
  await expect.element(page.getByText('EMEVD_Code_Inexact', { exact: false })).toBeVisible()
  await expect.element(text).toHaveAttribute('aria-readonly', 'true')
})
