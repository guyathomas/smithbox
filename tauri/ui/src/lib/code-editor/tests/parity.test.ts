/**
 * What CodeMirror would do otherwise by itself. Every expected value is what the C# gives (CodeEditorState.cs and
 * CodeEditorWidget.cs).
 */
import { expect, test } from 'vitest'
import { userEvent } from 'vitest/browser'
import { lua } from '../lua'
import { doc, keys, open, replaceKeys } from './drive'

const settled = () => new Promise((done) => setTimeout(done, 60))
const F = '{ControlOrMeta>}{Shift>}[BracketLeft]{/Shift}{/ControlOrMeta}'

test('redo puts the caret after what it brings back', async () => {
  const { click, shown } = await open({ doc: doc('one two three') })
  await click(5, { clickCount: 2 })
  expect(shown()).toBe('one <<two>> three')
  await keys('new{ControlOrMeta>}zy{/ControlOrMeta}')
  expect(shown()).toBe('one new| three')
  // However often, and whatever was selected meanwhile
  await keys('{ControlOrMeta>}z{/ControlOrMeta}')
  expect(shown()).toBe('one <<two>> three')
  await keys('{Home}{ControlOrMeta>}y{/ControlOrMeta}!')
  expect(shown()).toBe('one new!| three')
})

test('the undo of the browser itself is that of the editor', async () => {
  const { click, shown, view } = await open({ doc: doc('one two three') })
  const ask = (inputType: string) => {
    const event = new InputEvent('beforeinput', { inputType, bubbles: true, cancelable: true })
    view().contentDOM.dispatchEvent(event)
    return event.defaultPrevented
  }
  await click(5, { clickCount: 2 })
  expect(shown()).toBe('one <<two>> three')
  await keys('new')
  expect(ask('historyUndo')).toBe(true)
  expect(shown()).toBe('one <<two>> three')
  expect(ask('historyRedo')).toBe(true)
  expect(shown()).toBe('one new| three')
  // What it could do to the page and the text knows nothing of
  for (const type of ['deleteSoftLineBackward', 'deleteHardLineForward', 'formatBold']) expect(ask(type)).toBe(true)
  for (const type of ['insertText', 'insertCompositionText', 'deleteContentBackward']) expect(ask(type)).toBe(false)
})

test('a third click in a folded header takes that line, not what it hides', async () => {
  const { click, shown } = await open({ doc: doc('function a()\n\tb()\nend\nlast()'), language: lua })
  await click(2)
  await keys(F)
  await click(3, { clickCount: 3 })
  await keys('x')
  expect(shown()).toBe('x|\tb()\nend\nlast()')
})

test('dragging after a third click goes on by lines, and folds open for it', async () => {
  const { view, click, shown, screen } = await open({
    doc: doc('one\nfunction a()\n\tb()\nend\nlast()'),
    language: lua,
  })
  await click(6)
  await keys(F)
  const line = (part: string) => {
    const lines = [...screen.container.querySelectorAll('.cm-line')]
    const { left, right, top, bottom } = lines.find((one) => one.textContent.includes(part))!.getBoundingClientRect()
    return { left: left + 8, right: right - 8, y: (top + bottom) / 2 }
  }
  const mouse = (type: string, clientX: number, clientY: number, detail = 1) => {
    const init = { clientX, clientY, detail, buttons: type === 'mouseup' ? 0 : 1, bubbles: true, cancelable: true }
    view().contentDOM.dispatchEvent(new MouseEvent(type, init))
  }
  // Beside the dots, where the end of what is hidden would be
  const { left, right, y } = line('function')
  mouse('mousedown', right, y, 3)
  const folded = 'one\n<<function a()\n>>\tb()\nend\nlast()'
  expect(shown()).toBe(folded)
  mouse('mousemove', right - 20, y)
  expect(shown()).toBe(folded)
  mouse('mousemove', left, line('end').y)
  expect(shown()).toBe('one\n<<function a()\n\tb()\nend\n>>last()')
  mouse('mousemove', left, line('one').y)
  expect(shown()).toBe('<<one\nfunction a()\n>>\tb()\nend\nlast()')
  expect(view().state.selection.main.head).toBe(0)
  mouse('mouseup', left, line('one').y)
})

test.each([
  ['{ControlOrMeta>}{Shift>}{Backspace}{/Shift}{/ControlOrMeta}', 'ab |ef gh'],
  ['{ControlOrMeta>}{Shift>}{Delete}{/Shift}{/ControlOrMeta}', 'ab cd| gh'],
])('%s deletes a word', async (combination, expected) => {
  const { view, click, shown } = await open({ doc: doc('ab cdef gh') })
  await click(5)
  await keys(combination)
  await settled()
  expect(shown()).toBe(expected)
  expect(view().contentDOM.innerText).toBe(view().state.doc.toString())
})

test('up and down leave a selection from its start and its end', async () => {
  const { click, shown } = await open({ doc: doc('one two\nthree four\nfive six') })
  await click(8, { clickCount: 2 })
  await keys('{ArrowDown}')
  expect(shown()).toBe('one two\nthree four\nfive |six')
  await click(8, { clickCount: 2 })
  await keys('{ArrowUp}')
  expect(shown()).toBe('|one two\nthree four\nfive six')
})

test('page down leaves a selection from its end', async () => {
  const { click, shown } = await open({ doc: doc('one two\nthree four\nfive six') })
  await click(8, { clickCount: 2 })
  await keys('{PageDown}')
  expect(shown()).toBe('one two\nthree four\nfive six|')
})

test('shift+click drops the other carets', async () => {
  const { click, shown } = await open({ doc: doc('one two three') })
  await click(1)
  await click(5, { modifiers: ['Alt'] })
  await click(9, { modifiers: ['Shift'] })
  expect(shown()).toBe('one t<<wo t>>hree')
})

test('shift+click goes on from the match while the find bar has the keyboard', async () => {
  const { click, shown } = await open({ doc: doc('one two three four') })
  await click(0)
  await keys('{ControlOrMeta>}f{/ControlOrMeta}two')
  await settled()
  await click(14, { modifiers: ['Shift'] })
  expect(shown()).toBe('one <<two three >>four')
})

test('a held Enter replaces one match', async () => {
  const { click, screen, view } = await open({ doc: doc('a a a a a a') })
  await click(0)
  await keys(replaceKeys)
  await screen.getByPlaceholder('CODE_Find_Hint').fill('a')
  await screen.getByPlaceholder('CODE_Replace_Hint').fill('b')
  await keys('{Enter>4/}')
  await settled()
  expect(view().state.doc.toString()).toBe('b a a a a a')
})

test.each([
  ['{ControlOrMeta>}{ArrowRight}{/ControlOrMeta}', 4, 7, 'one two| three'],
  ['{ControlOrMeta>}{ArrowLeft}{/ControlOrMeta}', 7, 4, 'one |two three'],
])('%s only drops a selection', async (combination, anchor, head, expected) => {
  const { click, shown, view } = await open({ doc: doc('one two three') })
  await click(5)
  view().dispatch({ selection: { anchor, head } })
  await keys(combination)
  expect(shown()).toBe(expected)
})

test('the caret never comes to stand inside a character', async () => {
  const { click, view } = await open({ doc: doc('abcde\nab\u{1F600}cd') })
  await click(3)
  await keys('{ControlOrMeta>}{Shift>}k{/Shift}{/ControlOrMeta}{Enter}')
  expect(view().state.doc.toString()).toBe('ab\n\u{1F600}cd')
})

test.each(['{Alt>}', '{Control>}{Alt>}'])('keys while %s is still held', async (held) => {
  const { click, shown } = await open({ doc: doc('{}') })
  await click(1)
  await keys(`${held}{Enter}`)
  expect(shown()).toBe('{\n|}')
  await keys('{Backspace}')
  expect(shown()).toBe('{|}')
  await keys('{Delete}')
  expect(shown()).toBe('{|')
  await keys('{Home}{ArrowRight}{ArrowLeft}')
  expect(shown()).toBe('|{')
  await userEvent.keyboard('{/Alt}{/Control}')
})

test('a Backspace over a selection and those after it are one step', async () => {
  const { click, shown } = await open({ doc: doc('one two three') })
  await click(5, { clickCount: 2 })
  expect(shown()).toBe('one <<two>> three')
  await keys('{Backspace}{Backspace}{ControlOrMeta>}z{/ControlOrMeta}')
  expect(shown()).toBe('one <<two>> three')
})

test('an empty marker covers the run of symbols at its column', async () => {
  const items = [{ line: 0, column: 2, severity: 'error' as const, message: 'm' }]
  const { view } = await open({ doc: doc('a == b'), markers: { version: 1, items } })
  expect(view().contentDOM.querySelector('.code-marker')?.textContent).toBe('==')
})
