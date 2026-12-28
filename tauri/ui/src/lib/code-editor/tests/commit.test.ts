/** When what was typed is sent, to what, and what happens to it when Rust says no. */
import { tick } from 'svelte'
import { expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { finishEdits } from '$lib/kit'
import { flushCodeEditors, pendingCodeEdits } from '..'
import type { CodeDoc, CodeEdit, CommitResult, EditStatus, Refusal } from '../types'
import { doc, keys, later, open, type Target } from './drive'
import LiveHost from './LiveHost.svelte'

const applied = (version: number): CommitResult => ({ state: 'applied', version })
const refused = (message = 'no', at?: Refusal['at']): CommitResult => ({ state: 'refused', message, at })
const edit = (text: string, version = 1, id = 97, follows = false) => ({ text, target: { id }, version, follows })

/** Rust, whose answers come one after the other. */
function rust(...answers: CommitResult[]) {
  return () => Promise.resolve(answers.shift() ?? applied(99))
}
const settled = () => new Promise((resolve) => setTimeout(resolve))

test('leaving applies the text once, and not without a change', async () => {
  const { click, oncommit, other, shown } = await open({ oncommit: rust(applied(2)) })
  await click(0)
  await other()
  expect(oncommit).not.toHaveBeenCalled()
  await click(0)
  await keys('x')
  expect(oncommit).not.toHaveBeenCalled()
  await other()
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(edit('xone\ntwo'))
  await click(0)
  await other()
  expect(oncommit).toHaveBeenCalledOnce()
  // Typed and taken back
  await click(0)
  await keys('y{Backspace}')
  await other()
  expect(oncommit).toHaveBeenCalledOnce()
  expect(shown()).toBe('|xone\ntwo')
})

test('Escape closes one thing at a time and at last leaves with the text applied', async () => {
  const { click, text, oncommit, shown, screen } = await open({ doc: doc('local\nl') })
  await click(6)
  await keys('{End}o')
  await expect.element(screen.getByRole('listbox')).toBeVisible()
  await keys('{Escape}')
  await expect.element(screen.getByRole('listbox')).not.toBeInTheDocument()
  await keys('{ControlOrMeta>}f{/ControlOrMeta}')
  await expect.element(screen.getByRole('search')).toBeVisible()
  await click(0)
  await click(7, { modifiers: ['Alt'] })
  await keys('{Shift>}{ArrowRight}{/Shift}')
  expect(shown()).toBe('<<l>>ocal\nl<<o>>')
  await keys('{Escape}')
  await expect.element(screen.getByRole('search')).not.toBeInTheDocument()
  expect(shown()).toBe('<<l>>ocal\nl<<o>>')
  await keys('{Escape}')
  expect(shown()).toBe('local\nl<<o>>')
  await keys('{Escape}')
  expect(shown()).toBe('local\nlo|')
  await expect.element(text).toHaveFocus()
  expect(oncommit).not.toHaveBeenCalled()
  await keys('{Escape}')
  await expect.element(text).not.toHaveFocus()
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(edit('local\nlo'))
})

test('what belongs to the editor is not elsewhere', async () => {
  const { click, oncommit, screen } = await open({ doc: doc('alpha\nal') })
  await click(8)
  await keys('{End}p')
  await screen.getByRole('option').click()
  await keys('{ControlOrMeta>}h{/ControlOrMeta}')
  await screen.getByRole('textbox', { name: 'CODE_Find_Hint' }).click()
  await keys('a')
  await screen.getByRole('button', { name: 'CODE_Find_Next_TT' }).click()
  await click(1, { button: 'right' })
  await screen.getByRole('menuitem', { name: /^CODE_Menu_Select_All/ }).click()
  await screen.getByRole('button', { name: 'CODE_Find_Close_TT' }).click()
  expect(oncommit).not.toHaveBeenCalled()
  await keys('{Escape}{Escape}')
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(edit('alpha\nalpha'))
})

test('the window losing the focus is not leaving', async () => {
  const { click, oncommit, other, text } = await open()
  await click(0)
  await keys('x')
  const has = vi.spyOn(document, 'hasFocus').mockReturnValue(false)
  text.element().dispatchEvent(new FocusEvent('focusout', { bubbles: true }))
  has.mockRestore()
  expect(oncommit).not.toHaveBeenCalled()
  await other()
  expect(oncommit).toHaveBeenCalledOnce()
})

test('finishEdits applies and keeps the keyboard, also in the find bar', async () => {
  const { click, oncommit, text } = await open({ oncommit: rust(applied(2), refused(), applied(3)) })
  await click(0)
  await keys('x')
  finishEdits()
  // At once, so that a command after it comes after the edit
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(edit('xone\ntwo'))
  await expect.element(text).toHaveFocus()
  await settled()
  finishEdits()
  expect(oncommit).toHaveBeenCalledOnce()
  await keys('y{ControlOrMeta>}f{/ControlOrMeta}')
  finishEdits()
  expect(oncommit).toHaveBeenLastCalledWith(edit('xyone\ntwo', 2))
  await settled()
  // It was refused: the next save tries again
  finishEdits()
  expect(oncommit).toHaveBeenCalledTimes(3)
  expect(oncommit).toHaveBeenLastCalledWith(edit('xyone\ntwo', 2))
})

test('undoing after a save is an edit too', async () => {
  const { click, oncommit, other } = await open({ oncommit: rust(applied(2)) })
  await click(0)
  await keys('x')
  finishEdits()
  await settled()
  await keys('{ControlOrMeta>}z{/ControlOrMeta}')
  await other()
  expect(oncommit).toHaveBeenLastCalledWith(edit('one\ntwo', 2))
})

test('typing over an edit that has no answer yet', async () => {
  const first = later<CommitResult>()
  const answers = [first.promise, Promise.resolve(applied(3)), Promise.resolve(applied(4))]
  const { click, oncommit, handle, set } = await open({ oncommit: () => answers.shift()! })
  await click(0)
  await keys('x')
  const sent = handle().flush()
  // The same text isn't sent twice
  expect(handle().flush()).toBe(sent)
  await keys('y')
  finishEdits()
  expect(oncommit.mock.calls).toEqual([[edit('xone\ntwo')], [edit('xyone\ntwo', 1, 97, true)]])
  first.give(applied(2))
  await settled()
  expect(handle().flush()).toBeUndefined()
  // An answer from before the last edit changes nothing
  await set({ doc: doc('xone\ntwo', 2) })
  expect(handle().text().toString()).toBe('xyone\ntwo')
  await keys('z')
  finishEdits()
  expect(oncommit).toHaveBeenLastCalledWith(edit('xyzone\ntwo', 3))
})

test('typed back while an edit is on its way: that has to be sent as well', async () => {
  const { click, oncommit } = await open()
  await click(0)
  await keys('x')
  finishEdits()
  await keys('{Backspace}')
  finishEdits()
  expect(oncommit).toHaveBeenLastCalledWith(edit('one\ntwo', 1, 97, true))
})

test('refused text stays, with its place and message, until it is right', async () => {
  const states: EditStatus[] = []
  const { click, oncommit, other, screen, shown } = await open({
    oncommit: rust(refused('Bad line', { line: 1, column: 0 }), refused('Still bad'), applied(2)),
    onstatus: (status) => states.push(status),
  })
  const marks = () => screen.container.querySelectorAll('.code-marker.error').length
  await click(0)
  await keys('x')
  await other()
  await vi.waitFor(() => expect(marks()).toBe(1))
  expect(shown()).toBe('x|one\ntwo')
  const refusal = { message: 'Bad line', at: { line: 1, column: 0 } }
  expect(states.at(-1)).toEqual({ focused: false, pending: true, sending: false, refused: refusal })
  expect(pendingCodeEdits()).toEqual([{ key: 'a', refused: 'Bad line' }])
  // Leaving again asks again
  await click(0)
  await other()
  expect(oncommit).toHaveBeenCalledTimes(2)
  await vi.waitFor(() => expect(marks()).toBe(0))
  expect(states.at(-1)?.refused).toEqual({ message: 'Still bad' })
  // Typing keeps the message until there is an answer
  await click(0)
  await keys('y')
  expect(states.at(-1)?.refused).toEqual({ message: 'Still bad' })
  await other()
  await vi.waitFor(() => expect(states.at(-1)).toEqual({ focused: false, pending: false, sending: false }))
  expect(pendingCodeEdits()).toEqual([])
})

test('typed back to what the document has, nothing is refused any more', async () => {
  const states: EditStatus[] = []
  const { click, oncommit, other, screen } = await open({
    oncommit: rust(refused('Bad', { line: 0, column: 0 })),
    onstatus: (status) => states.push(status),
  })
  await click(0)
  await keys('x')
  finishEdits()
  await vi.waitFor(() => expect(states.at(-1)?.refused).toBeDefined())
  await keys('{Backspace}')
  expect(states.at(-1)).toEqual({ focused: true, pending: false, sending: false })
  expect(screen.container.querySelector('.code-marker')).toBeNull()
  await other()
  expect(oncommit).toHaveBeenCalledOnce()
})

test('a promise that fails is a refusal', async () => {
  const states: EditStatus[] = []
  const { click, other, handle, shown } = await open({
    oncommit: () => Promise.reject(new Error('gone')),
    ondiscard() {},
    onstatus: (status) => states.push(status),
  })
  await click(0)
  await keys('x')
  await other()
  await vi.waitFor(() => expect(states.at(-1)?.refused).toEqual({ message: 'gone' }))
  await expect(handle().flush()).resolves.toEqual(refused('gone'))
  expect(shown()).toBe('x|one\ntwo')
})

test('text from outside waits until the editor is left', async () => {
  const { click, set, other, shown, view } = await open({ doc: doc('a\nb\nc') })
  await click(4)
  await set({ doc: doc('a\nbb', 2) })
  expect(view().state.doc.toString()).toBe('a\nb\nc')
  await other()
  // The caret keeps its line and column as far as they are there
  expect(shown()).toBe('a\n|bb')
  await set({ doc: doc('c', 3) })
  expect(view().state.doc.toString()).toBe('c')
})

test('the text of an own edit comes back written anew', async () => {
  const states: EditStatus[] = []
  const { click, set, other, shown, oncommit } = await open({
    oncommit: rust(applied(2)),
    onstatus: (status) => states.push(status),
  })
  await click(4)
  await keys('  x')
  finishEdits()
  await set({ doc: doc('one\nx two', 2) })
  await settled()
  // Not under the user's hands
  expect(shown()).toBe('one\n  x|two')
  expect(states.at(-1)).toEqual({ focused: true, pending: false, sending: false })
  await other()
  expect(shown()).toBe('one\nx t|wo')
  expect(oncommit).toHaveBeenCalledOnce()
})

test('markers of a text that is written anew wait until it is shown', async () => {
  const { screen, click, set, other } = await open({ oncommit: rust(applied(2)) })
  const marked = () => [...screen.container.querySelectorAll('.code-marker')].map((mark) => mark.textContent)
  await click(4)
  await keys('  x')
  finishEdits()
  const items = [{ line: 1, column: 2, severity: 'error' as const, message: 'Bad' }]
  await set({ doc: doc('one\nx two', 2), markers: { version: 2, items } })
  await settled()
  expect(marked()).toEqual([])
  await other()
  expect(marked()).toEqual(['two'])
})

test('the same text again keeps caret, undo and what is typed; its version counts', async () => {
  const { click, set, oncommit, shown } = await open({ oncommit: rust(applied(2)) })
  await click(1)
  await keys('x')
  finishEdits()
  await settled()
  await set({ doc: doc('oxne\ntwo', 5) })
  await keys('y')
  await set({ doc: doc('oxne\ntwo', 6) })
  finishEdits()
  expect(oncommit).toHaveBeenLastCalledWith(edit('oxyne\ntwo', 6))
  await keys('{ControlOrMeta>}zz{/ControlOrMeta}')
  expect(shown()).toBe('o|ne\ntwo')
})

test('somebody else has changed the document: the edit says over what it was typed', async () => {
  const ondiscard = vi.fn()
  const { click, set, oncommit, other, shown } = await open({ oncommit: rust(refused('Conflict')), ondiscard })
  await click(0)
  await keys('x')
  await set({ doc: doc('theirs', 2) })
  await other()
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(edit('xone\ntwo', 1))
  // Refused text gives way to what the document has, but the host gets it
  await vi.waitFor(() => expect(shown()).toBe('t|heirs'))
  expect(ondiscard).toHaveBeenCalledExactlyOnceWith(edit('xone\ntwo', 1), { message: 'Conflict' })
})

test('refused text gives way to a new one only when nobody is in the editor', async () => {
  const ondiscard = vi.fn()
  const { click, set, shown } = await open({ oncommit: rust(refused()), ondiscard })
  await click(0)
  await keys('x')
  finishEdits()
  await settled()
  await set({ doc: doc('new', 2) })
  expect(shown()).toBe('x|one\ntwo')
  expect(ondiscard).not.toHaveBeenCalled()
})

test('another document: what was typed goes to the one before', async () => {
  const { click, set, oncommit, shown } = await open()
  await click(4)
  await keys('x')
  await set({ doc: doc('three', 7, 'b') })
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(edit('one\nxtwo'))
  expect(shown()).toBe('|three')
  // Its undo has nothing of the other
  await keys('{ControlOrMeta>}z{/ControlOrMeta}y')
  expect(shown()).toBe('y|three')
  finishEdits()
  expect(oncommit).toHaveBeenLastCalledWith(edit('ythree', 7, 98))
})

test('another document with the same text is still another one', async () => {
  const { click, set, oncommit, shown } = await open()
  await click(0)
  await keys('x{Backspace}')
  await set({ doc: doc('one\ntwo', 7, 'b') })
  await keys('{ControlOrMeta>}z{/ControlOrMeta}')
  expect(shown()).toBe('|one\ntwo')
  await keys('y')
  finishEdits()
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(edit('yone\ntwo', 7, 98))
})

test('text that was refused is not lost without a word when another document is shown', async () => {
  const ondiscard = vi.fn()
  const { click, set, oncommit, other } = await open({ oncommit: rust(refused('Bad'), refused('Late')), ondiscard })
  await click(0)
  await keys('x')
  await other()
  await settled()
  await set({ doc: doc('b', 1, 'b') })
  expect(ondiscard).toHaveBeenCalledExactlyOnceWith(edit('xone\ntwo'), { message: 'Bad' })
  expect(oncommit).toHaveBeenCalledOnce()
  // Refused only when it isn't shown any more
  await click(0)
  await keys('y')
  await set({ doc: doc('c', 1, 'c') })
  await vi.waitFor(() => expect(ondiscard).toHaveBeenCalledTimes(2))
  expect(ondiscard).toHaveBeenLastCalledWith(edit('yb', 1, 98), { message: 'Late' })
})

test('taken down, hidden or made read-only it applies the text', async () => {
  const { click, set, oncommit, text } = await open({ oncommit: rust(applied(2), applied(3), applied(4)) })
  await click(0)
  await keys('x')
  await set({ readonly: true })
  expect(oncommit).toHaveBeenLastCalledWith(edit('xone\ntwo'))
  await keys('y')
  await expect.element(text).toHaveTextContent('xonetwo')
  await set({ readonly: false })
  await keys('y')
  await set({ hidden: true })
  await vi.waitFor(() => expect(oncommit).toHaveBeenLastCalledWith(edit('xyone\ntwo', 2)))
  await set({ hidden: false })
  await click(0)
  await keys('z')
  await set({ mounted: false })
  expect(oncommit).toHaveBeenLastCalledWith(edit('zxyone\ntwo', 3))
  expect(oncommit).toHaveBeenCalledTimes(3)
  expect(pendingCodeEdits()).toEqual([])
})

test('a refusal after the editor is gone still reaches the host', async () => {
  const ondiscard = vi.fn()
  const { click, set } = await open({ oncommit: rust(refused('Too late')), ondiscard })
  await click(0)
  await keys('x')
  await set({ mounted: false })
  await vi.waitFor(() => expect(ondiscard).toHaveBeenCalledExactlyOnceWith(edit('xone\ntwo'), { message: 'Too late' }))
})

test('a read-only text is replaced also while it has the keyboard', async () => {
  const { click, set, shown } = await open({ readonly: true })
  await click(1)
  await set({ doc: doc('new', 2) })
  expect(shown()).toBe('n|ew')
})

test('discard forgets what was typed', async () => {
  const states: EditStatus[] = []
  const { click, handle, oncommit, other, shown } = await open({ onstatus: (status) => states.push(status) })
  await click(0)
  await keys('x')
  handle().discard()
  expect(shown()).toBe('o|ne\ntwo')
  expect(states.at(-1)).toEqual({ focused: true, pending: false, sending: false })
  await keys('{ControlOrMeta>}z{/ControlOrMeta}')
  await other()
  expect(shown()).toBe('o|ne\ntwo')
  expect(oncommit).not.toHaveBeenCalled()
})

test('the first line ending is that of the whole edit', async () => {
  const { click, oncommit, other, set } = await open({ doc: doc('a\r\nb\nc') })
  await click(0)
  await other()
  expect(oncommit).not.toHaveBeenCalled()
  await click(0)
  await keys('{Enter}')
  await other()
  expect(oncommit).toHaveBeenLastCalledWith(edit('\r\na\r\nb\r\nc'))
  await set({ doc: doc('one line', 1, 'b') })
  await click(0)
  await keys('{Enter}')
  await other()
  expect(oncommit).toHaveBeenLastCalledWith(edit('\none line', 1, 98))
})

test('several editors: each has its own text, and all can be applied', async () => {
  const first = await open({ label: 'Script', oncommit: rust(applied(2)) })
  const second = await open({ doc: doc('b', 4, 'b') as CodeDoc<Target>, oncommit: rust(refused('Bad')) })
  await first.click(0)
  await keys('x')
  await second.click(0)
  expect(first.oncommit).toHaveBeenCalledOnce()
  await keys('y')
  await settled()
  expect(pendingCodeEdits()).toEqual([{ key: 'b', refused: undefined }])
  await expect(flushCodeEditors((key) => key === 'a')).resolves.toEqual([])
  expect(second.oncommit).not.toHaveBeenCalled()
  await expect(flushCodeEditors()).resolves.toEqual([refused('Bad')])
  const expected: CodeEdit<Target> = edit('yb', 4, 98)
  expect(second.oncommit).toHaveBeenCalledExactlyOnceWith(expected)
  await expect(flushCodeEditors()).resolves.toHaveLength(1)
})

// Event and talk scripts: Rust writes the text anew after each edit
test('refused text stays when the save before it comes back written anew', async () => {
  const ondiscard = vi.fn()
  const { click, set, other, shown, oncommit } = await open({
    oncommit: rust(applied(2), refused('Syntax'), applied(3)),
    ondiscard,
  })
  await click(0)
  await keys('good ')
  finishEdits()
  await settled()
  await set({ doc: doc('good  one\ntwo', 2) })
  await keys('bad(')
  await other()
  await settled()
  expect(shown()).toBe('good bad(|one\ntwo')
  expect(oncommit).toHaveBeenLastCalledWith(edit('good bad(one\ntwo', 2))
  // Corrected, it is an edit of the same document
  await click(9)
  await keys('{Backspace}')
  await other()
  expect(oncommit).toHaveBeenLastCalledWith(edit('good badone\ntwo', 2))
  expect(ondiscard).not.toHaveBeenCalled()
})

test('refused text stays when the save before it comes back only after the refusal', async () => {
  const ondiscard = vi.fn()
  const states: EditStatus[] = []
  const { click, set, other, shown } = await open({
    oncommit: rust(applied(2), refused('Syntax')),
    onstatus: (status) => states.push(status),
    ondiscard,
  })
  await click(0)
  await keys('good ')
  finishEdits()
  await keys('bad(')
  await other()
  await settled()
  await set({ doc: doc('good  one\ntwo', 2) })
  expect(shown()).toBe('good bad(|one\ntwo')
  expect(states.at(-1)?.refused).toEqual({ message: 'Syntax' })
  // A later one takes its place
  await set({ doc: doc('theirs', 3) })
  expect(shown()).toBe('theirs|')
  expect(ondiscard).toHaveBeenCalledExactlyOnceWith(edit('good bad(one\ntwo', 2), { message: 'Syntax' })
})

test('text comes back before the answer to its edit while typing goes on', async () => {
  const first = later<CommitResult>()
  const answers = [first.promise, Promise.resolve(refused('Syntax'))]
  const { click, set, other, shown, oncommit } = await open({ oncommit: () => answers.shift()!, ondiscard() {} })
  await click(0)
  await keys('good ')
  finishEdits()
  await keys('bad(')
  await set({ doc: doc('good one\ntwo', 2) })
  first.give(applied(2))
  await settled()
  await other()
  await settled()
  expect(oncommit).toHaveBeenLastCalledWith(edit('good bad(one\ntwo', 2))
  expect(shown()).toBe('good bad(|one\ntwo')
})

test('an undo of the document that comes before the answer to the edit is shown', async () => {
  const answer = later<CommitResult>()
  const { click, set, other, shown } = await open({ oncommit: () => answer.promise })
  await click(0)
  await keys('x')
  await other()
  // The edit was version 2
  await set({ doc: doc('one\ntwo', 3) })
  answer.give(applied(2))
  await settled()
  expect(shown()).toBe('o|ne\ntwo')
  expect(pendingCodeEdits()).toEqual([])
})

test('an edit after one that is refused still says over which version it was typed', async () => {
  const answers = [later<CommitResult>(), later<CommitResult>()]
  const { click, oncommit } = await open({ oncommit: () => answers[oncommit.mock.calls.length - 1]!.promise })
  await click(0)
  await keys('(')
  finishEdits()
  await keys('{Backspace}x')
  finishEdits()
  expect(oncommit.mock.calls).toEqual([[edit('(one\ntwo')], [edit('xone\ntwo', 1, 97, true)]])
  answers[0]!.give(refused('Syntax'))
  answers[1]!.give(applied(2))
  await settled()
  expect(pendingCodeEdits()).toEqual([])
})

test('text that can not be sent is not lost without a word either', async () => {
  const heard = vi.fn((event: PromiseRejectionEvent) => event.preventDefault())
  window.addEventListener('unhandledrejection', heard)
  const { click, set, oncommit } = await open()
  await click(0)
  await keys('x')
  await set({ readonly: true, oncommit: undefined })
  await set({ doc: doc('other', 1, 'b') })
  await vi.waitFor(() => expect(heard).toHaveBeenCalledOnce())
  expect(heard.mock.calls[0]![0].reason).toEqual(new Error('CODE_Not_Applied'))
  expect(oncommit).not.toHaveBeenCalled()
  window.removeEventListener('unhandledrejection', heard)
})

test('the status of an editor that is gone', async () => {
  const states: EditStatus[] = []
  const { click, set } = await open({ onstatus: (status) => states.push(status) })
  await click(0)
  await keys('x')
  await set({ mounted: false })
  expect(states.at(-1)).toEqual({ focused: false, pending: false, sending: false })
})

test('a page may change its document and its markers in place', async () => {
  await page.viewport(900, 700)
  const oncommit = vi.fn(rust(refused('Conflict')))
  const ondiscard = vi.fn()
  const { container, component, getByRole } = await render(LiveHost, { oncommit, ondiscard })
  const text = getByRole('textbox', { name: 'Script' })
  component.mark()
  await vi.waitFor(() => expect(container.querySelector('.code-marker')?.textContent).toBe('one'))
  await text.click()
  await keys('x')
  component.change('theirs')
  await tick()
  await getByRole('button', { name: 'Other' }).click()
  expect(oncommit).toHaveBeenCalledExactlyOnceWith(edit('onex'))
  await expect.element(text).toHaveTextContent('theirs')
  expect(ondiscard).toHaveBeenCalledOnce()
  component.change('again')
  await expect.element(text).toHaveTextContent('again')
})
