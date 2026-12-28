import type { ComponentProps } from 'svelte'
import { expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError, projectApi } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { afterSelecting, setTexts, type MenuItem } from '..'
import { fakeLists, type FakeRow } from '../testing'
import List from './List.svelte'

setTexts({})
const names = (count: number): FakeRow[] =>
  Array.from({ length: count }, (_, at) => ({ id: at + 1, cells: [`row ${at}`, `name ${at}`] }))

async function setup(rows: FakeRow[], props: Partial<ComponentProps<typeof List>> = {}, more: MockHandlers = {}) {
  const mock = mockBackend()
  const lists = fakeLists({ test: rows }, mock.emit)
  mock.use({ ...lists.handlers, ...more })
  const page = await render(List, { source: 'test', ...props })
  const box = page.getByRole('listbox')
  const row = (name: string) => page.getByRole('option', { name, exact: true })
  const calls = (name: string) => mock.calls.filter((call) => call.name === name)
  const active = () => {
    const id = box.element().getAttribute('aria-activedescendant')
    return id ? document.getElementById(id)?.textContent?.trim() : undefined
  }
  return { page, mock, lists, box, row, calls, active }
}

test('100,000 rows: only those on screen exist, and End goes to the last', async () => {
  const { box, row, active, calls } = await setup(names(100_000))
  await expect.element(row('row 0 name 0')).toBeVisible()
  expect(document.querySelectorAll('[role=option]').length).toBeLessThan(40)
  box.element().scrollTop = 1_000_000
  await vi.waitFor(() => expect(document.querySelectorAll('[role=option]').length).toBeGreaterThan(10))
  await box.click({ position: { x: 5, y: 5 } })
  await userEvent.keyboard('{End}')
  await expect.element(row('row 99999 name 99999')).toBeVisible()
  await vi.waitFor(() => expect(active()).toBe('row 99999 name 99999'))
  // Asking for a few hundred rows, never for all
  for (const call of calls('list/window')) expect((call.args as { count: number }).count).toBeLessThan(200)
})

test('narrowing a wrapped list at the end keeps the last row in view', async () => {
  const rows = names(405).map((r) => ({ ...r, cells: [`Mortal Blade (second) ${r.id}`] }))
  const { box, row } = await setup(rows, { wrap: true })
  const end = row('Mortal Blade (second) 405')
  await expect.element(row('Mortal Blade (second) 1')).toBeVisible()
  const list = box.element() as HTMLElement
  list.scrollTop = list.scrollHeight
  await expect.element(end).toBeVisible()
  const height = end.element().getBoundingClientRect().height
  list.style.width = '80px'
  list.style.maxWidth = '80px'
  await vi.waitFor(() => {
    const last = end.element().getBoundingClientRect()
    expect(last.height).toBeGreaterThan(height)
    expect(last.bottom).toBeLessThanOrEqual(list.getBoundingClientRect().bottom + 1)
    expect(list.scrollHeight - list.scrollTop - list.clientHeight).toBeLessThanOrEqual(1)
  })
  list.scrollTop = 0
  await expect.element(row('Mortal Blade (second) 1')).toBeVisible()
  expect(list.scrollTop).toBe(0)
})

test('the cursor stays in view above the last row when a new column narrows the list', async () => {
  const rows = names(406).map((r) => ({ ...r, cells: [`Mortal Blade (second) ${r.id}`] }))
  const { box, row } = await setup(rows, { wrap: true, active: 405 })
  const current = row('Mortal Blade (second) 405')
  await expect.element(current).toBeVisible()
  const list = box.element() as HTMLElement
  list.scrollTop = list.scrollHeight
  await current.click()
  const height = current.element().getBoundingClientRect().height
  list.scrollTop -= height
  await vi.waitFor(() => expect(list.scrollHeight - list.scrollTop - list.clientHeight).toBeGreaterThan(1))
  list.style.maxWidth = '80px'
  list.style.maxHeight = '220px'
  await vi.waitFor(() => {
    const selected = current.element().getBoundingClientRect()
    const panel = list.getBoundingClientRect()
    expect(selected.height).toBeGreaterThan(height)
    expect(selected.top).toBeGreaterThanOrEqual(panel.top - 1)
    expect(selected.bottom).toBeLessThanOrEqual(panel.bottom + 1)
  })
  list.scrollTop = 0
  await expect.element(row('Mortal Blade (second) 1')).toBeVisible()
  list.style.maxWidth = '140px'
  await expect.element(current).not.toBeInTheDocument()
})

test('compact mode preserves the first visible row of a deep list', async () => {
  const { box, page, row } = await setup(names(10000), { wrap: true, rowHeight: 2 })
  await expect.element(row('row 0 name 0')).toBeVisible()
  const list = box.element() as HTMLElement
  const line = row('row 0 name 0').element().getBoundingClientRect().height
  list.scrollTop = line * 8000
  const anchor = row('row 8000 name 8000')
  await expect.element(anchor).toBeVisible()
  const top = anchor.element().getBoundingClientRect().top
  await page.rerender({ rowHeight: 1.4 })
  await vi.waitFor(() => {
    const rect = anchor.element().getBoundingClientRect()
    expect(rect.height).toBeLessThan(line)
    expect(Math.abs(rect.top - top)).toBeLessThan(1)
  })
})

test('pointer: click, Ctrl and Shift', async () => {
  const { row, lists } = await setup(names(50))
  await row('row 2 name 2').click()
  await vi.waitFor(() => expect([...lists.selected]).toEqual([3]))
  await row('row 5 name 5').click({ modifiers: ['Shift'] })
  await vi.waitFor(() => expect([...lists.selected]).toEqual([3, 4, 5, 6]))
  await row('row 4 name 4').click({ modifiers: ['ControlOrMeta'] })
  await vi.waitFor(() => expect([...lists.selected]).toEqual([3, 4, 6]))
  await expect.element(row('row 3 name 3')).toHaveAttribute('aria-selected', 'true')
  await expect.element(row('row 4 name 4')).toHaveAttribute('aria-selected', 'false')
})

test('keys move, extend, toggle and select all', async () => {
  const onactivate = vi.fn()
  const { row, lists, active } = await setup(names(50), { onactivate })
  await row('row 2 name 2').click()
  await userEvent.keyboard('{ArrowDown}')
  await vi.waitFor(() => expect([...lists.selected]).toEqual([4]))
  await userEvent.keyboard('{Shift>}{ArrowDown}{ArrowDown}{/Shift}')
  await vi.waitFor(() => expect([...lists.selected]).toEqual([4, 5, 6]))
  await userEvent.keyboard('{Shift>}{ArrowUp}{/Shift}')
  await vi.waitFor(() => expect([...lists.selected]).toEqual([4, 5]))
  await userEvent.keyboard('{Home}')
  await vi.waitFor(() => expect([...lists.selected]).toEqual([1]))
  await userEvent.keyboard('{ControlOrMeta>}a{/ControlOrMeta}')
  await vi.waitFor(() => expect(lists.selected.size).toBe(50))
  await userEvent.keyboard('{End}{Enter}')
  await vi.waitFor(() => expect(active()).toBe('row 49 name 49'))
  await userEvent.keyboard('{Enter}')
  expect(onactivate).toHaveBeenLastCalledWith(expect.objectContaining({ id: 50 }))
})

test('typing goes to the row that begins so', async () => {
  const rows = ['Ash', 'Beech', 'Birch', 'Cedar', 'Birch 2'].map((name, at) => ({ id: at + 1, cells: [name] }))
  const { row, active } = await setup(rows)
  await row('Ash').click()
  await userEvent.keyboard('bi')
  await vi.waitFor(() => expect(active()).toBe('Birch'))
  await new Promise((resolve) => setTimeout(resolve, 850))
  await userEvent.keyboard('b')
  await vi.waitFor(() => expect(active()).toBe('Birch 2'))
})

test('letters can be left to the shortcuts', async () => {
  const rows = ['Ash', 'Beech'].map((name, at) => ({ id: at + 1, cells: [name] }))
  const { row, active } = await setup(rows, { typing: false })
  await row('Ash').click()
  const seen: string[] = []
  const press = (event: KeyboardEvent) => void seen.push(event.key)
  addEventListener('keydown', press)
  await userEvent.keyboard('b')
  removeEventListener('keydown', press)
  expect(seen).toEqual(['b'])
  expect(active()).toBe('Ash')
})

test('headings are passed over', async () => {
  const heading = (id: number, name: string): FakeRow => ({ id, cells: [name], heading: true })
  const rows = [heading(10, 'First'), ...names(2), heading(11, 'Second'), { id: 3, cells: ['last'] }]
  const { row, lists } = await setup(rows)
  await row('row 1 name 1').click()
  await userEvent.keyboard('{ArrowDown}')
  await vi.waitFor(() => expect([...lists.selected]).toEqual([3]))
  await userEvent.keyboard('{Home}')
  await vi.waitFor(() => expect([...lists.selected]).toEqual([1]))
  await userEvent.keyboard('{ArrowUp}')
  await new Promise((resolve) => setTimeout(resolve, 50))
  expect([...lists.selected]).toEqual([1])
})

test('a changed document, a filter, and the selected row after it', async () => {
  const rows = names(1000)
  const { page, mock, lists, row } = await setup(rows)
  await row('row 3 name 3').click()
  lists.rows.test = [{ id: 5000, cells: ['new'] }, ...rows]
  lists.changed(mock)
  await expect.element(row('new')).toBeVisible()

  await page.rerender({ args: { filter: 'row 777' } })
  await expect.element(row('row 777 name 777')).toBeVisible()
  expect(document.querySelectorAll('[role=option]').length).toBe(1)
  await row('row 777 name 777').click()
  await vi.waitFor(() => expect([...lists.selected]).toEqual([778]))
  await page.rerender({ args: { filter: '' } })
  await expect.element(row('row 778 name 778')).toBeVisible()
  await expect.element(row('row 777 name 777')).toHaveAttribute('aria-selected', 'true')
})

test('a change while the list is being made is not lost', async () => {
  let release = () => {}
  const wait = new Promise<void>((resolve) => (release = resolve))
  const { mock, lists, row } = await setup(names(3), {}, {})
  const open = lists.handlers['list/refresh']!
  let first = true
  mock.use({
    'list/refresh': async (args, context) => {
      const answer = await open(args, context)
      if (first) {
        first = false
        await wait
      }
      return answer
    },
  })
  lists.changed(mock)
  await new Promise((resolve) => setTimeout(resolve, 30))
  lists.rows.test = [{ id: 9, cells: ['late'] }]
  lists.changed(mock)
  release()
  await expect.element(row('late')).toBeVisible()
})

test('scrolling on before the rows are there ends at the rows on screen', async () => {
  const { box, lists, mock, row, calls } = await setup(names(100_000))
  await expect.element(row('row 0 name 0')).toBeVisible()
  let release = () => {}
  mock.use({
    'list/window': async (args, context) => {
      await new Promise<void>((resolve) => (release = resolve))
      return lists.handlers['list/window']!(args, context)
    },
  })
  const asked = () => calls('list/window').length
  let answered = asked()
  box.element().scrollTop = 100_000
  for (const place of [200_000, 300_000, 1e9]) {
    await vi.waitFor(() => expect(asked()).toBe(answered + 1))
    answered++
    box.element().scrollTop = place
    await new Promise((resolve) => setTimeout(resolve, 50))
    if (place === 1e9) mock.use({ 'list/window': lists.handlers['list/window']! })
    release()
  }
  await expect.element(row('row 99999 name 99999')).toBeVisible()
})

test('a list that never gives the rows on screen is not asked for ever', async () => {
  const { calls, mock, lists, row } = await setup(names(100))
  await expect.element(row('row 0 name 0')).toBeVisible()
  mock.use({
    'list/window': (args, context) =>
      ({ ...(lists.handlers['list/window']!(args, context) as object), rows: [] }) as never,
  })
  const before = calls('list/window').length
  lists.changed(mock)
  await new Promise((resolve) => setTimeout(resolve, 200))
  expect(calls('list/window').length - before).toBeLessThan(8)
})

test('another project changes nothing here', async () => {
  const { mock, row, calls } = await setup(names(3))
  await expect.element(row('row 0 name 0')).toBeVisible()
  const cause = { kind: 'Replace' } as const
  mock.emit({ kind: 'doc-changed', project: 2, cause, version: 99, docs: [1], ids: 'All' })
  mock.emit({ kind: 'doc-changed', project: 1, cause, version: 99, docs: [7], ids: 'All' })
  await new Promise((resolve) => setTimeout(resolve, 30))
  expect(calls('list/refresh')).toEqual([])
})

test('a list that is closed on the other side is opened again, and closed at the end', async () => {
  const { page, mock, lists, row, calls } = await setup(names(3))
  await expect.element(row('row 0 name 0')).toBeVisible()
  await lists.handlers['list/close']!({ list: 1000 }, { project: 1, progress: () => {} })
  lists.rows.test = [{ id: 9, cells: ['back'] }]
  lists.changed(mock)
  await expect.element(row('back')).toBeVisible()
  await page.unmount()
  await vi.waitFor(() => expect(calls('list/close').map((call) => call.args)).toEqual([{ list: 1001 }]))
})

test('a failure is shown and can be tried again', async () => {
  let fail = true
  const { page, mock, lists, row } = await setup(names(3), {}, {})
  const open = lists.handlers['list/refresh']!
  mock.use({
    'list/refresh': (args, context) => {
      if (fail) throw new ApiError({ code: 'Io', message: 'no disk', details: null })
      return open(args, context)
    },
  })
  await expect.element(row('row 0 name 0')).toBeVisible()
  lists.changed(mock)
  await expect.element(page.getByRole('alert').getByText('no disk')).toBeVisible()
  // What was there stays
  await expect.element(row('row 0 name 0')).toBeInTheDocument()
  fail = false
  await page.getByRole('button', { name: 'EDITOR_Fault_Retry' }).click()
  await expect.element(page.getByRole('alert')).not.toBeInTheDocument()
})

test('the row being edited stays when it is scrolled away, and applies to its own object', async () => {
  const oncommit = vi.fn()
  const { page, box, mock, lists } = await setup(names(1000), { edits: true, oncommit })
  const field = page.getByLabelText('Name of 3', { exact: true })
  await field.fill('typed')
  box.element().scrollTop = 5000
  await expect.element(page.getByLabelText('Name of 240', { exact: true })).toBeInTheDocument()
  await expect.element(field).toHaveFocus()
  // The rows above it change meanwhile
  lists.rows.test = [{ id: 5000, cells: ['new', ''] }, ...lists.rows.test!]
  lists.changed(mock)
  await new Promise((resolve) => setTimeout(resolve, 100))
  await expect.element(field).toHaveFocus()
  expect(oncommit).not.toHaveBeenCalled()
  await userEvent.keyboard('{Enter}')
  expect(oncommit).toHaveBeenCalledExactlyOnceWith('typed', 3)
  await expect.element(box).toHaveFocus()
})

test('the same object twice is fine', async () => {
  const pinned = { id: 1, cells: ['pinned'] }
  const { page } = await setup([pinned, { id: 2, cells: ['other'] }, pinned])
  await expect.element(page.getByRole('option').nth(2)).toHaveTextContent('pinned')
})

test('the menu of a row selects it first', async () => {
  const run = vi.fn()
  const { page, row, lists, box } = await setup(names(5), {
    menu: (at) => [{ label: `Open ${at?.id}`, onselect: run }],
  })
  await row('row 2 name 2').click({ button: 'right' })
  await expect.element(page.getByRole('menuitem', { name: 'Open 3' })).toHaveFocus()
  await vi.waitFor(() => expect([...lists.selected]).toEqual([3]))
  await userEvent.keyboard('{Enter}')
  expect(run).toHaveBeenCalledOnce()
  await expect.element(page.getByRole('menuitem')).not.toBeInTheDocument()
  await expect.element(box).toHaveFocus()
  await userEvent.keyboard('{Shift>}{F10}{/Shift}')
  await expect.element(page.getByRole('menuitem', { name: 'Open 3' })).toHaveFocus()
  await userEvent.keyboard('{Escape}')
  expect(run).toHaveBeenCalledOnce()
})

test('a menu that has to be asked for opens when it is there', async () => {
  const answers: ((items: MenuItem[]) => void)[] = []
  const { page, row } = await setup(names(5), {
    menu: () => new Promise<MenuItem[]>((resolve) => answers.push(resolve)),
  })
  await row('row 1 name 1').click({ button: 'right' })
  await vi.waitFor(() => expect(answers).toHaveLength(1))
  expect(page.getByRole('menuitem').query()).toBeNull()
  // The user has gone on
  await row('row 2 name 2').click({ button: 'right' })
  await vi.waitFor(() => expect(answers).toHaveLength(2))
  answers[0]!([{ label: 'Old', onselect: () => {} }])
  answers[1]!([{ label: 'New', onselect: () => {} }])
  await expect.element(page.getByRole('menuitem', { name: 'New' })).toBeVisible()
  expect(page.getByText('Old').query()).toBeNull()
})

test('rows can be dragged to a place, and Escape stops it', async () => {
  const ondrop = vi.fn()
  const { row, lists } = await setup(names(5), {
    drag: (at) => ({ data: at.id, label: at.cells[0]! }),
    over: (_, at, where) => where !== 'into' && at?.id !== 2,
    ondrop: (data, at, where) => ondrop(data, at?.id, where),
  })
  await row('row 0 name 0').click()
  await vi.waitFor(() => expect([...lists.selected]).toEqual([1]))
  const middle = (element: Element, part: number) => {
    const box = element.getBoundingClientRect()
    return { clientX: box.left + 20, clientY: box.top + box.height * part }
  }
  const send = (type: string, target: EventTarget, at: { clientX: number; clientY: number }) =>
    target.dispatchEvent(
      new PointerEvent(type, {
        bubbles: true,
        isPrimary: true,
        pointerId: 1,
        buttons: type === 'pointerup' ? 0 : 1,
        ...at,
      }),
    )
  document.querySelector<HTMLElement>('[role=listbox]')!.setPointerCapture = () => {}
  const from = row('row 0 name 0').element()
  const to = row('row 3 name 3').element()
  send('pointerdown', from, middle(from, 0.5))
  send('pointermove', window, middle(to, 0.4))
  send('pointermove', window, middle(to, 0.8))
  send('pointerup', window, middle(to, 0.8))
  expect(ondrop).toHaveBeenCalledExactlyOnceWith(1, 4, 'after')

  send('pointerdown', from, middle(from, 0.5))
  send('pointermove', window, middle(to, 0.4))
  await userEvent.keyboard('{Escape}')
  send('pointerup', window, middle(to, 0.4))
  expect(ondrop).toHaveBeenCalledTimes(1)
})

// WebKit puts the text cursor into a field that a pressed pointer enters
test('a drag across the fields of the rows leaves the focus at the list', async () => {
  const ondrop = vi.fn()
  const { page, box } = await setup(names(5), {
    edits: true,
    drag: (at) => ({ data: at.id, label: at.cells[0]! }),
    over: (_, at, where) => !!at && where !== 'into',
    ondrop: (data, at) => ondrop(data, at?.id),
  })
  await page.getByLabelText('Name of 5').click()
  await userEvent.dragAndDrop(page.getByRole('option').first(), page.getByLabelText('Name of 3'), {
    sourcePosition: { x: 5, y: 5 },
  })
  expect(ondrop).toHaveBeenCalledExactlyOnceWith(1, 3)
  await expect.element(box).toHaveFocus()
})

test('a tree opens and closes by key, and Left goes to the parent', async () => {
  const branch = (open: boolean): FakeRow[] => [
    { id: 1, cells: ['root'], open },
    ...(open
      ? [
          { id: 2, cells: ['leaf'], depth: 1 },
          { id: 3, cells: ['leaf 2'], depth: 1 },
        ]
      : []),
  ]
  const ontoggle = vi.fn()
  const { page, mock, lists, active } = await setup(branch(false), { tree: true, ontoggle }).catch((error) => {
    throw error
  })
  ontoggle.mockImplementation((_: unknown, open: boolean) => {
    lists.rows.test = branch(open)
    lists.changed(mock)
  })
  await page.getByRole('treeitem', { name: 'root' }).click()
  await userEvent.keyboard('{ArrowRight}')
  await expect.element(page.getByRole('treeitem', { name: 'leaf 2' })).toBeVisible()
  const tree = page.getByRole('tree').element()
  const at = () => document.getElementById(tree.getAttribute('aria-activedescendant')!)?.textContent?.trim()
  await userEvent.keyboard('{End}')
  await vi.waitFor(() => expect(at()).toBe('leaf 2'))
  await userEvent.keyboard('{ArrowLeft}')
  await vi.waitFor(() => expect(at()).toMatch(/root$/))
  await userEvent.keyboard('{ArrowLeft}')
  await expect.element(page.getByRole('treeitem', { name: 'leaf 2' })).not.toBeInTheDocument()
  void active
})

test('holding an arrow key asks for few selections and ends at the right row', async () => {
  const { row, lists, calls, mock } = await setup(names(500))
  const select = lists.handlers['list/select']!
  mock.use({
    'list/select': async (args, context) => {
      await new Promise((resolve) => setTimeout(resolve, 20))
      return select(args, context)
    },
  })
  await row('row 0 name 0').click()
  await userEvent.keyboard('{ArrowDown>30/}')
  await vi.waitFor(() => expect([...lists.selected]).toEqual([31]))
  expect(calls('list/select').length).toBeLessThan(20)
  await expect.element(row('row 30 name 30')).toHaveAttribute('aria-selected', 'true')
})

test('a filter that is kept in Rust: clearing it shows the selected row', async () => {
  const rows = names(1000)
  const { mock, lists, row } = await setup(rows, { view: { editor: 'param', view: 1 } })
  const filter = (view: number) =>
    mock.emit({ kind: 'view-changed', project: 1, editor: 'param', view, change: 'Filter' })
  await expect.element(row('row 0 name 0')).toBeVisible()
  lists.rows.test = [rows[700]!]
  filter(2)
  await new Promise((resolve) => setTimeout(resolve, 30))
  await expect.element(row('row 0 name 0')).toBeVisible()
  filter(1)
  await row('row 700 name 700').click()
  await vi.waitFor(() => expect([...lists.selected]).toEqual([701]))
  await expect.element(row('row 700 name 700')).toHaveAttribute('aria-selected', 'true')
  lists.rows.test = rows
  filter(1)
  await expect.element(row('row 701 name 701')).toBeVisible()
})

test('an active row that the list gets only afterwards, as after a paste, is scrolled to', async () => {
  const { page, mock, lists, row } = await setup(names(20), { active: 1 })
  await expect.element(row('row 0 name 0')).toBeVisible()
  await page.rerender({ active: 901 })
  await new Promise((resolve) => setTimeout(resolve, 30))
  lists.rows.test = names(1000)
  lists.changed(mock)
  await expect.element(row('row 900 name 900')).toBeVisible()
})

test('what is done with the selected rows waits for the keys before it', async () => {
  const { row, lists, mock, calls } = await setup(names(500))
  const select = lists.handlers['list/select']!
  mock.use({
    'list/select': async (args, context) => {
      await new Promise((resolve) => setTimeout(resolve, 60))
      return select(args, context)
    },
    'edit/undo': () => null as never,
  })
  await row('row 0 name 0').click()
  await userEvent.keyboard('{ArrowDown}{ArrowDown}')
  const act = () => projectApi(1).call('edit/undo', { editor: 'test', view: 0 })
  const done = afterSelecting(act)
  // A later key is not for it
  await userEvent.keyboard('{ArrowDown}')
  await done
  const order = mock.calls.filter(({ name }) => name === 'list/select' || name === 'edit/undo')
  const before = order[order.findIndex(({ name }) => name === 'edit/undo') - 1]
  expect(before?.args).toMatchObject({ rows: { id: 3 } })
  await vi.waitFor(() => expect([...lists.selected]).toEqual([4]))
  expect(calls('list/select').length).toBeGreaterThan(2)
})

test('Shift begins at the active row, also when that was selected elsewhere', async () => {
  const { page, mock, row, lists } = await setup(names(20), { active: 1 })
  await row('row 0 name 0').click()
  await vi.waitFor(() => expect([...lists.selected]).toEqual([1]))
  lists.selected = new Set([6])
  lists.active = 6
  mock.emit({ kind: 'view-changed', project: 1, editor: 'test', view: 0, change: 'Selection' })
  await page.rerender({ active: 6 })
  await expect.element(row('row 5 name 5')).toHaveAttribute('aria-selected', 'true')
  await row('row 7 name 7').click({ modifiers: ['Shift'] })
  await vi.waitFor(() => expect([...lists.selected]).toEqual([6, 7, 8]))
})

test('a key right after a filter is for what the filter finds', async () => {
  const { page, mock, lists, row } = await setup(names(1000))
  await row('row 3 name 3').click()
  await vi.waitFor(() => expect([...lists.selected]).toEqual([4]))
  const refresh = lists.handlers['list/refresh']!
  mock.use({
    'list/refresh': async (args, context) => {
      await new Promise((resolve) => setTimeout(resolve, 80))
      return refresh(args, context)
    },
  })
  await page.rerender({ args: { filter: 'row 77' } })
  await userEvent.keyboard('{ArrowDown}')
  await vi.waitFor(() => expect([...lists.selected]).toEqual([78]))
})

/** Asks for other rows, which don't come before `release`. */
async function searching({ page, mock, lists }: Awaited<ReturnType<typeof setup>>, filter: string) {
  let release = (_?: ApiError) => {}
  const wait = new Promise<void>((resolve, reject) => (release = (error) => (error ? reject(error) : resolve())))
  const refresh = lists.handlers['list/refresh']!
  mock.use({
    'list/refresh': async (args, context) => {
      await wait
      return refresh(args, context)
    },
  })
  await page.rerender({ args: { filter } })
  return release
}

test('keys right after a filter are for what the filter finds, one after another', async () => {
  const onactivate = vi.fn()
  const all = await setup(names(1000), { onactivate })
  const { row, lists } = all
  await row('row 3 name 3').click()
  await vi.waitFor(() => expect([...lists.selected]).toEqual([4]))
  const release = await searching(all, 'row 77')
  await userEvent.keyboard(
    '{ArrowDown}{ArrowDown}{Enter}{ArrowDown}{Shift>}{ArrowDown}{/Shift}{ControlOrMeta>} {/ControlOrMeta}',
  )
  expect(onactivate).not.toHaveBeenCalled()
  release()
  await afterSelecting(async () => {})
  expect(onactivate).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ cells: ['row 770', 'name 770'] }))
  await vi.waitFor(() => expect([...lists.selected]).toEqual([772]))
})

test('a click and a menu are newer than the keys that still wait', async () => {
  const onactivate = vi.fn()
  const all = await setup(names(20), { onactivate, menu: () => [{ label: 'Delete', onselect: () => {} }] })
  const { page, row, lists } = all
  await row('row 3 name 3').click()
  let release = await searching(all, 'row')
  await userEvent.keyboard('{Enter}')
  await row('row 5 name 5').click()
  release()
  await afterSelecting(async () => {})
  await vi.waitFor(() => expect([...lists.selected]).toEqual([6]))
  expect(onactivate).not.toHaveBeenCalled()

  release = await searching(all, 'ro')
  await userEvent.keyboard('{ControlOrMeta>}a{/ControlOrMeta}')
  await row('row 6 name 6').click({ button: 'right' })
  await expect.element(page.getByText('Delete')).toBeVisible()
  release()
  await afterSelecting(async () => {})
  await new Promise((resolve) => setTimeout(resolve, 30))
  expect([...lists.selected]).toEqual([7])
})

test('keys that wait are for nothing when the search fails or the list is gone', async () => {
  const onactivate = vi.fn()
  const all = await setup(names(20), { onactivate })
  await all.row('row 3 name 3').click()
  let release = await searching(all, 'row 1')
  await userEvent.keyboard('{ArrowDown}{Enter}')
  release(new ApiError({ code: 'Internal', message: 'No answer', details: null }))
  await expect.element(all.page.getByText('No answer')).toBeVisible()
  expect(onactivate).not.toHaveBeenCalled()
  // The rows from before are still there to be used
  await userEvent.keyboard('{Enter}')
  expect(onactivate).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ id: 4 }))

  release = await searching(all, 'row 2')
  await userEvent.keyboard('{ArrowDown}{Enter}')
  await all.page.unmount()
  release()
  await new Promise((resolve) => setTimeout(resolve, 30))
  expect(onactivate).toHaveBeenCalledOnce()
})

test.for([
  ['Ctrl+A', '{ControlOrMeta>}a{/ControlOrMeta}'],
  ['Ctrl+Space', '{ControlOrMeta>} {/ControlOrMeta}'],
  ['an arrow', '{ArrowDown}'],
] as const)('what waits for the selection is not for a later key: %s', async ([, later]) => {
  const all = await setup(names(1000))
  const { row, mock, lists } = all
  await row('row 3 name 3').click()
  await vi.waitFor(() => expect([...lists.selected]).toEqual([4]))
  const release = await searching(all, 'row 77')
  let selected: number[] = []
  mock.use({ 'edit/undo': () => ((selected = [...lists.selected]), null as never) })
  await userEvent.keyboard('{ArrowDown}')
  const done = afterSelecting(() => projectApi(1).call('edit/undo', { editor: 'test', view: 0 }))
  await userEvent.keyboard(later)
  release()
  await done
  expect(selected).toEqual([78])
  await vi.waitFor(() => expect([...lists.selected]).not.toEqual([78]))
})
