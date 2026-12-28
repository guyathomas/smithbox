/** Folds, markers, the mouse, going to a line, settings, and several editors on a page. */
import { expect, test, vi } from 'vitest'
import { page as browser, userEvent } from 'vitest/browser'
import { mockBackend } from '$lib/api/mock'
import { flushCodeEditors, lua, pendingCodeEdits } from '..'
import { doc, keys, later, open } from './drive'
import type { CommitResult } from '../types'

const ctrl = (key: string) => `{ControlOrMeta>}${key}{/ControlOrMeta}`
/** The editor has drawn itself and knows how high its lines are. */
const measured = async () => {
  await new Promise(requestAnimationFrame)
  await new Promise(requestAnimationFrame)
}
const SCRIPT = 'function a()\n  if x then\n    y()\n  end\nend\nz()'

const lines = (container: Element) => [...container.querySelectorAll('.cm-line')].map((line) => line.textContent)
const gutter = (container: Element, line: number) => {
  const all = [...container.querySelectorAll<HTMLElement>('.code-folds .cm-gutterElement')]
  return all.filter((element) => element.style.visibility !== 'hidden')[line]!
}

async function unchanged({ other, oncommit, view }: Awaited<ReturnType<typeof open>>) {
  await other()
  expect(oncommit).not.toHaveBeenCalled()
  expect(view().state.doc.toString()).toBe(SCRIPT)
}

test('the gutter folds nested blocks and the dots reopen only the outer block', async () => {
  const editor = await open({ doc: doc(SCRIPT), language: lua })
  const { click, shown, screen } = editor
  const { container } = screen
  await click(27)
  await userEvent.click(gutter(container, 1))
  expect(lines(container)).toEqual(['function a()', '  if x then...', '  end', 'end', 'z()'])
  // A caret in what is hidden goes to the line that is seen
  expect(shown()).toContain('if x then|')
  await userEvent.click(gutter(container, 0))
  expect(lines(container)).toEqual(['function a()...', 'end', 'z()'])
  await userEvent.click(container.querySelector('.code-dots')!)
  // The one in it is still closed
  expect(lines(container)).toHaveLength(5)
  await unchanged(editor)
})

test('the fold keys unfold the inner block and fold the outer block', async () => {
  const editor = await open({ doc: doc(SCRIPT), language: lua })
  const {
    click,
    screen: { container },
  } = editor
  await userEvent.click(gutter(container, 1))
  expect(lines(container)).toHaveLength(5)
  await click(16)
  await keys('{ControlOrMeta>}{Shift>}[BracketRight]{/Shift}{/ControlOrMeta}')
  expect(lines(container)).toHaveLength(6)
  await click(1)
  await keys('{ControlOrMeta>}{Shift>}[BracketLeft]{/Shift}{/ControlOrMeta}')
  expect(lines(container)).toHaveLength(3)
  await unchanged(editor)
})

test('the menu unfolds and folds all blocks', async () => {
  const editor = await open({ doc: doc(SCRIPT), language: lua })
  const { click, screen } = editor
  const { container } = screen
  await userEvent.click(gutter(container, 0))
  expect(lines(container)).toHaveLength(3)
  await click(1, { button: 'right' })
  await screen.getByRole('menuitem', { name: 'CODE_Menu_Unfold_All' }).click()
  expect(lines(container)).toHaveLength(6)
  await click(1, { button: 'right' })
  await screen.getByRole('menuitem', { name: 'CODE_Menu_Fold_All' }).click()
  expect(lines(container)).toHaveLength(3)
  await unchanged(editor)
})

test('typing, finding and going into what is folded open it', async () => {
  const { click, shown, screen, handle } = await open({ doc: doc(SCRIPT), language: lua })
  const { container } = screen
  await userEvent.click(gutter(container, 0))
  await click(1)
  await keys(ctrl('f') + 'y()')
  expect(lines(container)).toHaveLength(6)
  await keys('{Escape}')
  await userEvent.click(gutter(container, 0))
  handle().goTo(2)
  await expect.poll(() => lines(container).length).toBe(6)
  expect(shown()).toContain('    |y()')
  // The arrows go past it
  await userEvent.click(gutter(container, 0))
  await click(3)
  await keys('{ArrowDown}')
  expect(shown()).toContain('\nend|')
  await keys('{ArrowUp}{End}')
  expect(shown()).toContain('function a()|')
  expect(lines(container)).toHaveLength(3)
  await keys('{ArrowRight}')
  expect(shown()).toContain('\n|end')
  await keys('{ArrowLeft}')
  expect(shown()).toContain('function a()|')
  expect(lines(container)).toHaveLength(3)
  await keys('{Enter}')
  expect(shown()).toContain('function a()\n|\n  if')
  expect(lines(container)).toHaveLength(7)
})

test('a text that is written anew keeps folds, caret and place', async () => {
  const long = Array.from({ length: 80 }, (_, at) => `function f${at}()\n  x${at}()\nend`).join('\n')
  const { screen, set, view, handle, shown } = await open({ doc: doc(long), language: lua })
  handle().goTo(150, { column: 3 })
  await expect.poll(() => view().scrollDOM.scrollTop).toBeGreaterThan(1000)
  // One in the middle of what is seen
  const { top: above, height } = view().scrollDOM.getBoundingClientRect()
  const arrows = [...screen.container.querySelectorAll('.code-folds .code-fold')]
  await userEvent.click(arrows.find((arrow) => arrow.getBoundingClientRect().top > above + height / 2)!.parentElement!)
  await expect.poll(() => screen.container.querySelectorAll('.code-dots').length).toBe(1)
  await measured()
  const top = view().scrollDOM.scrollTop
  await set({ doc: doc(long.replaceAll('x', 'xx').replace('f0', 'first'), 2) })
  await measured()
  expect(view().scrollDOM.scrollTop).toBe(top)
  expect(screen.container.querySelectorAll('.code-dots')).toHaveLength(1)
  expect(shown().split('\n')[150]).toBe('fun|ction f50()')
  // Another one doesn't
  await set({ doc: doc(long, 1, 'b') })
  await expect.poll(() => view().scrollDOM.scrollTop).toBe(0)
  expect(shown().startsWith('|')).toBe(true)
  await keys(ctrl('{End}'))
  expect(screen.container.querySelector('.code-dots')).toBeNull()
})

test('markers belong to a version, and move with the text', async () => {
  const marker = { line: 1, column: 0, severity: 'error' as const, message: 'Bad' }
  const answer = later<CommitResult>()
  const { screen, click, set, other } = await open({
    markers: { version: 2, items: [marker] },
    oncommit: () => answer.promise,
  })
  const marked = () => [...screen.container.querySelectorAll('.code-marker')].map((mark) => mark.textContent)
  expect(marked()).toEqual([])
  await set({ markers: { version: 1, items: [marker] } })
  expect(marked()).toEqual(['two'])
  await click(0)
  await keys('x{Enter}')
  expect(marked()).toEqual(['two'])
  await set({ markers: { version: 2, items: [{ ...marker, line: 2, column: 1 }] } })
  expect(marked()).toEqual([])
  await other()
  answer.give({ state: 'applied', version: 2 })
  await expect.poll(marked).toEqual(['wo'])
})

test('the mouse: words, lines, more carets, selecting', async () => {
  const { click, shown, screen, other } = await open({ doc: doc('foo.bar == "x y"\nsecond') })
  await click(5, { clickCount: 2 })
  expect(shown()).toBe('foo.<<bar>> == "x y"\nsecond')
  await click(8, { clickCount: 2 })
  expect(shown()).toBe('foo.bar <<==>> "x y"\nsecond')
  await click(8, { clickCount: 3 })
  expect(shown()).toBe('<<foo.bar == "x y"\n>>second')
  await click(1)
  await click(5, { modifiers: ['Shift'] })
  expect(shown()).toBe('f<<oo.b>>ar == "x y"\nsecond')
  await click(1)
  await click(19, { modifiers: ['Alt'] })
  expect(shown()).toBe('f|oo.bar == "x y"\nse|cond')
  // A press beside the text of a line goes to its end
  await userEvent.click(screen.getByRole('textbox', { name: 'Script' }), { position: { x: 500, y: 8 } })
  expect(shown()).toBe('foo.bar == "x y"|\nsecond')
  // Alt and Shift mean nothing while the keyboard is elsewhere
  await other()
  await click(1, { modifiers: ['Alt'] })
  expect(shown()).toBe('f|oo.bar == "x y"\nsecond')
  await other()
  await click(5, { modifiers: ['Shift'] })
  expect(shown()).toBe('foo.b|ar == "x y"\nsecond')
})

test('a press on a number is one at the start of the line', async () => {
  const { click, shown, screen } = await open({ doc: doc('one\ntwo\nthree') })
  const number = (line: number) =>
    screen.container.querySelectorAll('.cm-lineNumbers .cm-gutterElement')[line]! as HTMLElement
  await click(1)
  await userEvent.click(number(2))
  expect(shown()).toBe('one\n|two\nthree')
  await userEvent.click(number(3), { modifiers: ['Shift'] })
  expect(shown()).toBe('one\n<<two\n>>three')
  await userEvent.click(number(1), { modifiers: ['Alt'] })
  expect(shown()).toBe('|one\n<<two\n>>three')
  // Dragged over the text and over the numbers
  await userEvent.dragAndDrop(number(1), number(2))
  expect(shown()).toBe('<<one\n>>two\nthree')
  await userEvent.click(number(2), { clickCount: 3 })
  expect(shown()).toBe('one\n<<two\n>>three')
})

test('going to a line waits for its document and for being seen', async () => {
  const { handle, set, shown, view, text, click } = await open({ doc: doc('a\n\tb\nc') })
  handle().goTo(1)
  expect(shown()).toBe('a\n\t|b\nc')
  await expect.element(text).not.toHaveFocus()
  handle().goTo(99, { focus: true })
  expect(shown()).toBe('a\n\tb\n|c')
  await expect.element(text).toHaveFocus()
  handle().goTo(0, { unlessFocused: true })
  expect(shown()).toBe('a\n\tb\n|c')
  const long = 'x\n'.repeat(300)
  handle().goTo(200, { key: 'b' })
  expect(shown()).toBe('a\n\tb\n|c')
  await set({ hidden: true })
  await set({ doc: doc(long, 1, 'b') })
  await set({ hidden: false })
  const seen = () => {
    const box = view().scrollDOM.getBoundingClientRect()
    return (view().coordsAtPos(400)!.top - box.top) / box.height
  }
  await expect.poll(seen).toBeCloseTo(0.4, 1)
  // It is done only once
  await set({ doc: doc('one\ntwo') })
  await click(0)
  await set({ doc: doc(long, 1, 'b') })
  expect(shown().startsWith('|')).toBe(true)
})

test('going to a line is given up when another document is shown', async () => {
  const { handle, set, shown } = await open({ doc: doc('a\nb\nc'), hidden: true })
  handle().goTo(2)
  await set({ doc: doc('d\ne\nf', 1, 'b') })
  await set({ hidden: false })
  await measured()
  expect(shown()).toBe('|d\ne\nf')
  handle().goTo(1, { key: 'c' })
  await set({ doc: doc('a\nb\nc') })
  await set({ doc: doc('g\nh', 1, 'c') })
  await measured()
  expect(shown()).toBe('|g\nh')
})

test('the place in the text is still there after it was hidden', async () => {
  const { set, view, screen } = await open({ doc: doc('x\n'.repeat(300)) })
  await measured()
  view().scrollDOM.scrollTop = 1500
  await measured()
  await set({ hidden: true })
  await measured()
  view().scrollDOM.scrollTop = 0
  await set({ hidden: false })
  await expect.poll(() => view().scrollDOM.scrollTop).toBe(1500)
  expect(screen.container.querySelector('.cm-line')).not.toBeNull()
})

test('the line of the caret is told with what moved it', async () => {
  const told = vi.fn()
  const { click, handle, set, other } = await open({
    doc: doc('a\nb\nc'),
    oncaretline: ({ line, by, focused, pending }) => told(line, by, focused, pending),
  })
  expect(told).not.toHaveBeenCalled()
  await click(2)
  expect(told).toHaveBeenLastCalledWith(1, 'click', true, false)
  await click(3)
  await keys('{ArrowDown}')
  expect(told).toHaveBeenLastCalledWith(2, 'keys', true, false)
  await keys('{Enter}')
  expect(told).toHaveBeenLastCalledWith(3, 'typing', true, true)
  expect(told).toHaveBeenCalledTimes(3)
  await keys(ctrl('f') + 'a')
  expect(told).toHaveBeenLastCalledWith(0, 'find', true, true)
  await other()
  handle().goTo(2)
  expect(told).toHaveBeenLastCalledWith(2, 'goto', false, true)
  await set({ doc: doc('z', 1, 'b') })
  expect(told).toHaveBeenLastCalledWith(0, 'text', false, false)
  // Also when nothing of it can be seen
  told.mockClear()
  await set({ doc: doc('z', 1, 'c') })
  expect(told).toHaveBeenCalledExactlyOnceWith(0, 'text', false, false)
})

test('the settings count at once and for every editor', async () => {
  const defaults = {
    Interface_CodeEditor_TabSize: 4,
    Interface_CodeEditor_InsertSpaces: false,
    Interface_CodeEditor_ShowWhitespace: false,
    Interface_CodeEditor_AutoComplete: true,
  }
  const values: Record<string, unknown> = { Interface_CodeEditor_TabSize: 2, Interface_CodeEditor_InsertSpaces: true }
  const mock = mockBackend({ 'settings/get': () => values as never })
  const { click, shown, screen, view } = await open({ doc: doc('') })
  await expect.poll(() => view().state.tabSize).toBe(2)
  await click(0)
  await keys('{Tab}a{Tab}')
  expect(shown()).toBe('  a |')
  values.Interface_CodeEditor_ShowWhitespace = true
  values.Interface_CodeEditor_AutoComplete = false
  mock.emit({ kind: 'settings-changed', keys: [] })
  await expect.poll(() => screen.container.querySelectorAll('.cm-highlightSpace').length).toBeGreaterThan(0)
  await keys('foo fo')
  await expect.element(screen.getByRole('listbox')).not.toBeInTheDocument()
  mock.use({ 'settings/get': () => defaults as never })
  mock.emit({ kind: 'settings-changed', keys: [] })
  await expect.poll(() => view().state.tabSize).toBe(4)
})

test('two editors have nothing in common', async () => {
  const first = await open({ doc: doc('foo one', 1, 'a'), label: 'First' })
  const second = await open({ doc: doc('foo two', 1, 'b'), label: 'Second' })
  await first.click(0)
  await keys(ctrl('f') + 'foo')
  await keys('{Escape}x')
  expect(second.shown()).toBe('|foo two')
  await second.click(7)
  expect(first.oncommit).toHaveBeenCalledOnce()
  expect(second.oncommit).not.toHaveBeenCalled()
  await keys('{F3}')
  await expect.element(second.screen.getByRole('textbox', { name: 'CODE_Find_Hint' })).toHaveValue('')
  await keys('{Escape}y')
  expect(pendingCodeEdits().map(({ key }) => key)).toEqual(['a', 'b'])
  // Only those that are asked for. What is on its way already isn't sent again
  void flushCodeEditors((key) => key === 'a')
  expect(second.oncommit).not.toHaveBeenCalled()
  void flushCodeEditors()
  expect(first.oncommit).toHaveBeenCalledOnce()
  expect(second.oncommit).toHaveBeenCalledOnce()
})

test('taken down it leaves nothing behind', async ({ onTestFinished }) => {
  const added = new Map<string, number>()
  const count = (by: number) => (type: string) => void added.set(type, (added.get(type) ?? 0) + by)
  const spies = [window, document].flatMap((target) => [
    vi.spyOn(target, 'addEventListener').mockImplementation(function (this: EventTarget, type, ...rest) {
      count(1)(type)
      return EventTarget.prototype.addEventListener.call(this, type, ...rest)
    }),
    vi.spyOn(target, 'removeEventListener').mockImplementation(function (this: EventTarget, type, ...rest) {
      count(-1)(type)
      return EventTarget.prototype.removeEventListener.call(this, type, ...rest)
    }),
  ])
  const ended = vi.spyOn(Worker.prototype, 'terminate')
  onTestFinished(() => {
    vi.useRealTimers()
    for (const spy of [...spies, ended]) spy.mockRestore()
  })
  const hover = vi.fn(() => null)
  const page = await open({
    doc: doc('foo foo'),
    language: lua,
    hover,
    complete: () => [],
    link: { test: () => true, open() {} },
  })
  await page.click(3)
  await keys(' f')
  await keys('o')
  await expect.element(page.screen.getByRole('listbox')).toBeVisible()
  await page.set({ mounted: false })
  // Svelte's own, for the whole page
  const before = [...added]
  await page.set({ mounted: true })
  await page.click(1)
  await keys(ctrl('f'))
  await page.screen.getByRole('button', { name: 'CODE_Find_Regex_TT' }).click()
  // WebKit can skip buttons in the Tab order. The regex must reach the field to start the worker.
  await page.screen.getByRole('textbox', { name: 'CODE_Find_Hint' }).fill('(a+)+$')
  // Vitest advances fake timers while waiting for browser commands. Move over the actual
  // characters synchronously so the last hover is still pending one millisecond before it fires.
  await measured()
  const view = page.view()
  const move = (at: number) => {
    const { left, right, top, bottom } = view.coordsForChar(at)!
    const clientX = (left + right) / 2
    const clientY = (top + bottom) / 2
    view.contentDOM.dispatchEvent(new MouseEvent('mousemove', { bubbles: true, clientX, clientY }))
  }
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
  hover.mockClear()
  move(5)
  vi.advanceTimersByTime(350)
  expect(hover).toHaveBeenCalledOnce()
  hover.mockClear()
  const timers = vi.getTimerCount()
  move(1)
  expect(vi.getTimerCount()).toBeGreaterThan(timers)
  vi.advanceTimersByTime(349)
  expect(hover).not.toHaveBeenCalled()
  await page.set({ mounted: false })
  expect([...added]).toEqual(before)
  expect(ended).toHaveBeenCalled()
  vi.advanceTimersByTime(450)
  expect(hover).not.toHaveBeenCalled()
})

test('it works without the settings of the program', async () => {
  mockBackend({})
  const heard = vi.fn((event: PromiseRejectionEvent) => event.preventDefault())
  window.addEventListener('unhandledrejection', heard)
  const { click, shown, screen } = await open()
  await click(0)
  await keys('tw')
  await expect.element(screen.getByRole('listbox')).toBeVisible()
  await keys('{Tab}{Tab}')
  expect(shown()).toBe('two\t|\ntwo'.replace('\t|', '\t|one'.slice(0, 2)))
  window.removeEventListener('unhandledrejection', heard)
  mockBackend({ 'settings/get': () => ({}) as never })
})

test('the window losing the keyboard is not leaving', async () => {
  const { click, oncommit, text } = await open()
  await click(0)
  await keys('x')
  // As the browser says it: the field is still the active one
  const spy = vi.spyOn(document, 'hasFocus').mockReturnValue(false)
  text.element().dispatchEvent(new FocusEvent('focusout', { bubbles: true }))
  spy.mockRestore()
  expect(oncommit).not.toHaveBeenCalled()
  await browser.viewport(900, 700)
  await keys('y')
  expect(oncommit).not.toHaveBeenCalled()
})

test('the dots of a fold show what is wrong in it', async () => {
  const marker = { line: 2, column: 4, severity: 'warning' as const, message: 'Odd' }
  const { screen, set } = await open({ doc: doc(SCRIPT), language: lua })
  await userEvent.click(gutter(screen.container, 0))
  const dots = () => screen.container.querySelector('.code-dots')!
  expect(dots().hasAttribute('data-severity')).toBe(false)
  await set({ markers: { version: 1, items: [marker] } })
  expect(dots().getAttribute('data-severity')).toBe('warning')
})
