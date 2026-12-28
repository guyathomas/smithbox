import { EditorView } from '@codemirror/view'
import { expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { ApplyEsdCode, EsdCodeText, EsdCodeWords } from '../../../bindings/ed-esd/tools'
import { handlers, panel } from '../testing'
import { esd, gotoAt, lineOf, placeAt } from './language'
import Tool from './Tool.test.svelte'

setTexts({
  ESD_Code_Machines: '{0} machines',
  ESD_Code_Problem: 'Line {0}, column {1}: {2}',
  ESD_Code_Warning: 'Line {0}: {1}',
})

const text = `def m1():
    state 0:
        if GetFlag(70) == 1:
            SetFlag(71, 1)
            state 1:
                x0()
                goto 5
        else: goto 9
    state 5:
        stop

def x0():
    state 0:
        goto 0
`
const code: EsdCodeText = {
  version: 4,
  file: 3,
  name: 't300000',
  text,
  machines: [
    {
      id: '1',
      name: 'm1',
      alias: null,
      line: 0,
      states: [
        [1, '0'],
        [4, '1'],
        [8, '5'],
      ],
    },
    { id: '2147483647', name: 'x0', alias: 'Ask', line: 11, states: [[12, '0']] },
  ],
  inexact: null,
  warnings: [{ line: 7, column: 19, message: 'No state 9' }],
}
const words: EsdCodeWords = {
  commands: [{ name: 'SetFlag', signature: 'SetFlag(flag, state)  Sets a flag' }],
  functions: [{ name: 'GetFlag', signature: 'GetFlag(flag)' }],
}

let project = 700
async function setup(more: MockHandlers = {}) {
  const mock = mockBackend({
    ...handlers,
    'esd/code/text': () => code,
    'esd/code/words': () => words,
    'esd/code/select': () => null,
    'esd/code/follow': () => null,
    ...more,
  })
  const page = await render(Tool, { which: 'code', project: ++project })
  const box = page.getByRole('textbox', { name: 'ESD_Window_Code' })
  await expect.element(box).toBeVisible()
  const editor = EditorView.findFromDOM(page.container.querySelector<HTMLElement>('.cm-editor')!)!
  return {
    page,
    box,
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
    esd.tokenize(line, 0, (start, end, kind) => found.push(`${kind} ${line.slice(start, end)}`))
    return found.join('|')
  }
  expect(parts('  elif GetFlag (arg0) >= .5f && r7 != CallStatus: goto -3  # so')).toBe(
    'keyword elif|function GetFlag|operator (|builtin arg0|operator )|operator >=|number .5f|operator &&|builtin r7|' +
      'operator !=|builtin CallStatus|operator :|keyword goto|operator -|number 3|comment # so',
  )
  expect(parts('raw("a\\"#") call.Done() argx r8 "open')).toBe(
    'function raw|operator (|string "a\\"#"|operator )|builtin call|operator .|function Done|operator (|operator )|string "open',
  )
})

test('a place in a script is known', () => {
  const lines = text.split('\n')
  const doc = { line: (at: number) => lines[at]!, lineCount: lines.length }
  const at = (line: number) => {
    const place = placeAt(doc, line)
    return place && `${place.machine}/${place.state}`
  }
  expect([0, 1, 3, 5, 6, 7, 9, 10, 13].map(at)).toEqual([
    'm1/null',
    'm1/0',
    'm1/0',
    'm1/1',
    'm1/1',
    'm1/0',
    'm1/5',
    'm1/5',
    'x0/0',
  ])
  expect(placeAt({ line: () => '  state 1:' }, 3)).toBeUndefined()
  expect(lineOf(doc, { machine: 'x0', state: null })).toBe(11)
  expect(lineOf(doc, { machine: 'x0', state: '0' })).toBe(12)
  expect(lineOf(doc, { machine: 'x0', state: '5' })).toBeUndefined()
  expect(gotoAt('  if x: goto  5', 14, '5')).toBe('5')
  expect(gotoAt('  goto -5', 8, '5')).toBe('-5')
  expect(gotoAt('  nogoto 5', 9, '5')).toBeUndefined()
})

test('what is typed is applied once the script is left', async () => {
  let shown = code
  const { page, editor, sent, click } = await setup({
    'esd/code/text': () => shown,
    'esd/code/apply': (args) => {
      shown = { ...code, version: 5, text: (args as ApplyEsdCode).text }
      return { state: 'Applied', version: 5, problem: null, has_new_comments: true }
    },
    'esd/code/write-comments': () => null,
  })
  await expect.element(page.getByText('2 machines')).toBeVisible()
  await expect.element(page.getByRole('button', { name: 'Line 8: No state 9' })).toBeVisible()
  await click('71, 1')
  await userEvent.keyboard('9')
  await expect.element(page.getByText('ESD_Code_Not_Applied', { exact: true })).toBeVisible()
  ;(document.activeElement as HTMLElement).blur()
  const typed = text.replace('71', '971')
  await vi.waitFor(() =>
    expect(sent('esd/code/apply')).toEqual([{ view: 0, file: 3, text: typed, version: 4, follows: false }]),
  )
  await vi.waitFor(() => expect(sent('esd/code/write-comments')).toEqual([{ file: 3 }]))
  await expect.element(page.getByText('ESD_Code_Not_Applied', { exact: true })).not.toBeInTheDocument()
  expect(editor.state.doc.toString()).toBe(typed)
})

test('the script and the other panels point at the same place', async () => {
  let shown = { ...panel, block: { block: 11, state: '5' } }
  const { editor, sent, click, mock } = await setup({ 'esd/view': () => shown })
  await vi.waitFor(() => expect(caretLine(editor)).toBe(8))
  await click('x0()')
  await vi.waitFor(() => expect(sent('esd/code/select')).toEqual([{ view: 0, file: 3, machine: 'm1', state: '1' }]))
  // Still in it, then in the one around it
  await userEvent.keyboard('{ArrowDown}{ArrowDown}')
  await vi.waitFor(() => expect(sent('esd/code/select')).toHaveLength(2))
  expect(sent('esd/code/select')[1]).toEqual({ view: 0, file: 3, machine: 'm1', state: '0' })
  // Another machine is selected in another panel
  editor.contentDOM.blur()
  shown = { ...panel, version: 2, machine: '2147483647', block: null! }
  mock.emit({ kind: 'view-changed', project, editor: 'esd', view: 0, change: 'Active' })
  await vi.waitFor(() => expect(caretLine(editor)).toBe(11))
  expect(sent('esd/code/select')).toHaveLength(2)
})

test('links, suggestions and explanations', async () => {
  const { page, sent, click, editor } = await setup({
    'esd/code/hover': () => ({
      signature: 'SetFlag(flag, state)',
      description: 'Sets what is asked later',
      params: [],
      returns: '',
      notes: [],
      unverified: false,
    }),
  })
  await click('5\n        else', { modifiers: ['ControlOrMeta'] })
  await vi.waitFor(() => expect(sent('esd/code/follow')).toEqual([{ view: 0, machine: 'm1', state: '5' }]))
  await vi.waitFor(() => expect(caretLine(editor)).toBe(8))
  await click('x0()', { modifiers: ['ControlOrMeta'] })
  await vi.waitFor(() => expect(sent('esd/code/follow')[1]).toEqual({ view: 0, machine: 'x0', state: null }))
  await vi.waitFor(() => expect(caretLine(editor)).toBe(11))
  // No number after a goto
  await click('71, 1', { modifiers: ['ControlOrMeta'] })
  expect(sent('esd/code/follow')).toHaveLength(2)

  const box = editor.coordsForChar(text.indexOf('SetFlag') + 1)!
  const { left, top } = editor.contentDOM.getBoundingClientRect()
  await userEvent.hover(editor.contentDOM, { position: { x: box.left - left, y: box.top - top + 4 } })
  await expect.element(page.getByText('Sets what is asked later')).toBeVisible()
  expect(sent('esd/code/hover')).toEqual([{ file: 3, line: '            SetFlag(71, 1)', start: 12, end: 19 }])

  await click('stop')
  await userEvent.keyboard('Se')
  await expect.element(page.getByRole('option', { name: 'SetFlag', exact: true })).toBeVisible()
})

test('a file that a script would change is only read', async () => {
  const { page, box } = await setup({ 'esd/code/text': () => ({ ...code, inexact: '1 machine would change' }) })
  await expect.element(page.getByText('ESD_Code_Inexact', { exact: false })).toBeVisible()
  await expect.element(box).toHaveAttribute('aria-readonly', 'true')
})
