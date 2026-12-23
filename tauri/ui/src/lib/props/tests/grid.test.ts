import { expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { ProjectApi, Widget } from '$lib/api'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { ComponentProps } from 'svelte'
import { defineParts } from '..'
import { GridEdits } from '../grid.svelte'
import type { Place } from '../parts'
import { fakeProps, refusal, type FakeRow } from '../testing'
import Grid from './Grid.svelte'

setTexts({})
const number: Widget = { kind: 'Number', step: 1 }
const text: Widget = { kind: 'Text', multiline: false }

async function setup(
  rows: FakeRow[],
  props: ComponentProps<typeof Grid> = {},
  columns?: Parameters<typeof fakeProps>[1],
) {
  const other = rows.map((row) => ({ ...row, value: row.value?.map((part) => `${part}0`) }))
  const fake = fakeProps({ 1: rows, 2: other }, columns)
  const mock = mockBackend(fake.handlers)
  const page = await render(Grid, props)
  const change = () => fake.changed(mock)
  change()
  const field = (name: string) => page.getByRole('textbox', { name, exact: true })
  return { fake, mock, page, field, change, edits: () => fake.sent.map(({ objects, edit }) => ({ objects, edit })) }
}

test('an edit goes to Rust as text and the answer is shown', async () => {
  const { field, edits } = await setup([{ path: 'HP', widget: number, value: ['10'] }])
  await expect.element(field('HP')).toHaveValue('10')
  await field('HP').fill('25')
  await userEvent.keyboard('{Enter}')
  await expect.element(field('HP')).toHaveValue('25')
  expect(edits()).toEqual([{ objects: [1], edit: { kind: 'Set', path: 'HP', text: ['25'] } }])
})

test('an edit after the selection moved reaches the first object', async () => {
  const { page, field, edits, fake } = await setup([{ path: 'HP', widget: number, value: ['10'] }])
  await field('HP').fill('25')
  page.component.select(2)
  await vi.waitFor(() => expect(page.getByRole('table').query()).not.toBeNull())
  await expect.element(field('HP')).toHaveValue('25')
  await userEvent.keyboard('{Tab}')
  await vi.waitFor(() => expect(edits()).toEqual([{ objects: [1], edit: { kind: 'Set', path: 'HP', text: ['25'] } }]))
  await expect.element(field('HP')).toHaveValue('100')
  expect(fake.objects[1]![0]!.value).toEqual(['25'])
})

test('a list that selects on pointer down: the edit reaches the first object', async () => {
  const { page, field, edits } = await setup([{ path: 'HP', widget: number, value: ['10'] }])
  await field('HP').fill('25')
  await page.getByRole('button', { name: 'Second' }).click()
  await expect.element(field('HP')).toHaveValue('100')
  expect(edits().map(({ objects }) => objects)).toEqual([[1]])
})

test('until the rows of the new target are there, fields belong to the old one', async () => {
  const { page, mock, fake, field, edits } = await setup([{ path: 'HP', widget: number, value: ['10'] }])
  await expect.element(field('HP')).toHaveValue('10')
  let answer = () => {}
  const wait = new Promise<void>((resolve) => (answer = resolve))
  const rows = fake.handlers['props/rows']!
  mock.use({ 'props/rows': async (args, context) => (await wait, rows(args, context)) })
  page.component.select(2)
  await field('HP').fill('11')
  answer()
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(edits().map(({ objects }) => objects)).toEqual([[1]]))
  await expect.element(field('HP')).toHaveValue('100')
})

test('a refused text shows why, and Escape gives it up', async () => {
  const { page, field, fake } = await setup([{ path: 'HP', widget: number, value: ['10'] }])
  fake.check = () => {
    throw refusal('300 is too much')
  }
  await field('HP').fill('300')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByRole('alert')).toHaveTextContent('300 is too much')
  await expect.element(field('HP')).toHaveValue('300')
  await field('HP').click()
  await userEvent.keyboard('{Escape}')
  await expect.element(field('HP')).toHaveValue('10')
  await expect.element(page.getByRole('alert')).not.toBeInTheDocument()
})

test('several objects: a hint where they differ, and only the part that was typed is sent', async () => {
  const vector: Widget = { kind: 'Vector', labels: ['X', 'Y'], step: 0.1 }
  const { page, field, edits } = await setup([
    { path: 'HP', widget: number, value: ['10'] },
    { path: 'Position', widget: vector, value: ['1', '2'] },
  ])
  page.component.select(1, 2)
  await expect.element(field('HP')).toHaveValue('')
  await expect.element(field('HP')).toHaveAttribute('placeholder', 'KIT_Multiple_Values')
  await field('Position Y').fill('7')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() =>
    expect(edits()).toEqual([{ objects: [1, 2], edit: { kind: 'Set', path: 'Position', text: [null, '7'] } }]),
  )
})

test('steps by keyboard, and a drag that is given up', async () => {
  const { page, field, fake } = await setup([{ path: 'HP', widget: number, value: ['10'] }])
  await field('HP').click()
  await userEvent.keyboard('{Control>}{ArrowUp}{/Control}')
  await vi.waitFor(() => expect(fake.sent.at(-1)?.edit).toEqual({ kind: 'Step', path: 'HP', part: 0, steps: 1 }))
  const grip = page.container.querySelector('.handle')!
  // A pointer that only exists in the test can't be captured
  grip.setPointerCapture = () => {}
  const at = (type: string, clientX: number) =>
    new PointerEvent(type, { clientX, clientY: 5, bubbles: true, isPrimary: true, pointerId: 1, buttons: 1 })
  grip.dispatchEvent(at('pointerdown', 100))
  grip.dispatchEvent(at('pointermove', 104))
  await vi.waitFor(() => expect(fake.sent.at(-1)).toMatchObject({ command: 'live', edit: { kind: 'Step', steps: 4 } }))
  document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
  await vi.waitFor(() => expect(fake.sent.at(-1)?.command).toBe('cancel'))
})

test('bools, enums and long lists of options', async () => {
  const { page, fake } = await setup([
    { path: 'On', widget: { kind: 'Bool' }, value: ['True'] },
    {
      path: 'Kind',
      widget: {
        kind: 'Enum',
        options: {
          Inline: [
            { value: 'A', label: '0: A' },
            { value: 'B', label: '1: B' },
          ],
        },
      },
      value: ['A'],
    },
    { path: 'Sound', widget: { kind: 'Enum', options: { Named: 'sounds' } }, value: ['2'] },
  ])
  await page.getByRole('checkbox', { name: 'On' }).click()
  await vi.waitFor(() => expect(fake.sent.at(-1)?.edit).toMatchObject({ path: 'On', text: ['False'] }))
  await expect.element(page.getByRole('checkbox', { name: 'On' })).not.toBeChecked()
  await page.getByRole('combobox', { name: 'Kind: 0: A' }).click()
  await page.getByRole('option', { name: '1: B' }).click()
  await vi.waitFor(() => expect(fake.sent.at(-1)?.edit).toMatchObject({ path: 'Kind', text: ['B'] }))
  // A number that has a name can be typed too
  await expect.element(page.getByRole('combobox', { name: 'Sound: sounds 2' })).toBeVisible()
  const number = page.getByRole('textbox', { name: 'Sound', exact: true })
  await number.fill('99')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(fake.sent.at(-1)?.edit).toMatchObject({ path: 'Sound', text: ['99'] }))
})

test('flags: quick clicks add up', async () => {
  const options = { Inline: [1, 2, 4, 2 ** 31].map((bit) => ({ value: String(bit), label: `bit ${bit}` })) }
  const { page, fake } = await setup([{ path: 'Mask', widget: { kind: 'Flags', options }, value: ['1'] }])
  await page.getByRole('button', { name: 'PROPS_Flags' }).click()
  const boxes = page.getByRole('dialog', { name: 'Mask' }).getByRole('checkbox')
  await expect.element(boxes.nth(0)).toBeChecked()
  const all = boxes.elements() as HTMLInputElement[]
  all[1]!.click()
  await Promise.resolve()
  all[3]!.click()
  await vi.waitFor(() => expect(fake.objects[1]![0]!.value).toEqual([String(3 + 2 ** 31)]))
})

test('flags: rows from before the last click do not undo it', async () => {
  const options = { Inline: [1, 2, 4].map((bit) => ({ value: String(bit), label: `bit ${bit}` })) }
  const { page, fake, mock } = await setup([{ path: 'Mask', widget: { kind: 'Flags', options }, value: ['0'] }])
  await page.getByRole('button', { name: 'PROPS_Flags' }).click()
  const boxes = page.getByRole('dialog', { name: 'Mask' }).getByRole('checkbox')
  await expect.element(boxes.nth(2)).toBeVisible()
  const all = boxes.elements() as HTMLInputElement[]
  // The rows with the first click are on their way, and the second edit takes long
  const { 'props/rows': rows, 'props/edit': edit } = fake.handlers
  const slow: (() => void)[] = []
  const wait = () => new Promise<void>((resolve) => slow.push(resolve))
  mock.use({
    'props/rows': async (args, call) => {
      const answer = rows!(args, call)
      await wait()
      return answer
    },
  })
  all[0]!.click()
  await vi.waitFor(() => expect(slow.length).toBe(1))
  mock.use({
    'props/rows': rows!,
    'props/edit': async (args, call) => {
      await wait()
      return edit!(args, call)
    },
  })
  all[1]!.click()
  await vi.waitFor(() => expect(slow.length).toBe(2))
  slow[0]!()
  await new Promise((resolve) => setTimeout(resolve, 100))
  all[2]!.click()
  slow[1]!()
  await vi.waitFor(() => expect(slow.length).toBe(3))
  slow[2]!()
  await vi.waitFor(() => expect(fake.objects[1]![0]!.value).toEqual(['7']))
})

test('colours: a part that was not changed is not sent', async () => {
  const { page, field, fake } = await setup([
    { path: 'Tint', widget: { kind: 'Color', alpha: true, max: 1 }, value: ['0.123456', '0', '1', '0.5'] },
  ])
  await expect.element(field('Tint R')).toHaveValue('0.123456')
  await page.getByRole('button', { name: /^Tint/ }).click()
  await page.getByRole('slider', { name: 'KIT_Color_Alpha' }).fill('0.25')
  await vi.waitFor(() => expect(fake.sent.at(-1)?.command).toBe('live'))
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(fake.sent.at(-1)?.command).toBe('edit'))
  expect(fake.sent.at(-1)?.edit).toMatchObject({ text: [null, null, null, '0.25'] })
})

const list = (): FakeRow[] => [
  { path: 'Items', widget: { kind: 'List', resizable: true }, value: ['2'], children: 2 },
  { path: 'Items[0]', widget: text, value: ['a'], depth: 1 },
  { path: 'Items[1]', widget: text, value: ['b'], depth: 1 },
  { path: 'After', widget: text, value: ['c'] },
]

test('groups open and close; entries are added and removed one click at a time', async () => {
  const { page, field, edits } = await setup(list())
  await expect.element(field('After')).toBeVisible()
  await expect.element(field('Items[0]')).not.toBeInTheDocument()
  await page.getByRole('button', { name: 'PROPS_Open' }).click()
  await expect.element(field('Items[1]')).toBeVisible()
  await page.getByRole('button', { name: 'EDITOR_PropEdit_Add_List_Entry_TT' }).click()
  await vi.waitFor(() => expect(edits().at(-1)?.edit).toEqual({ kind: 'Insert', path: 'Items', index: 2 }))
  const remove = () => page.getByRole('button', { name: 'EDITOR_PropEdit_Remove_List_Entry_TT' }).nth(0).element()
  await vi.waitFor(() => expect(remove()).not.toHaveAttribute('aria-disabled', 'true'))
  const button = remove() as HTMLButtonElement
  button.click()
  button.click()
  await vi.waitFor(() => expect(edits().at(-1)?.edit).toEqual({ kind: 'Remove', path: 'Items', index: 0 }))
  expect(edits()).toHaveLength(2)
  await page.getByRole('button', { name: 'PROPS_Close' }).click()
  await expect.element(field('Items[0]')).not.toBeInTheDocument()
})

test('columns to compare with are only for reading, and what differs is marked', async () => {
  const cells = [{ text: ['5'], differs: true }, { text: ['4'] }, { text: ['6'], differs: true }, {}]
  const { page, field } = await setup([{ path: 'HP', widget: number, cells }], {}, [
    { label: 'Project', kind: 'Edited' },
    { label: 'Vanilla', kind: 'Vanilla' },
    { label: 'Other', kind: 'Other' },
    { label: 'Row', kind: 'Compared' },
  ])
  await expect.element(field('HP')).toHaveValue('5')
  await expect.element(page.getByRole('columnheader', { name: 'Vanilla' })).toBeVisible()
  expect(page.getByRole('textbox').elements()).toHaveLength(1)
  const marks = [...page.container.querySelectorAll('[data-column]')].map((cell) => cell.getAttribute('data-mark'))
  expect(marks).toEqual(['modified', 'other', 'other-modified', 'other'])
})

test('the menu copies and reverts', async () => {
  const menu = () => [{ label: 'Pin' }]
  const { page, mock, field, edits } = await setup(
    [{ path: 'HP', name: 'hp', widget: number, cells: [{ text: ['5'], differs: true }] }],
    { menu },
  )
  await field('HP').click({ button: 'right' })
  // The field has the focus now, but nothing is typed in it
  await userEvent.keyboard('{Escape}')
  await page.getByText('HP', { exact: true }).click({ button: 'right' })
  await expect.element(page.getByRole('menuitem', { name: 'Pin' })).toBeVisible()
  await page.getByRole('menuitem', { name: 'PROPS_Copy_Value' }).click()
  await vi.waitFor(() => expect(mock.calls.at(-1)).toMatchObject({ name: 'platform/write-clipboard', args: '5' }))
  await page.getByText('HP', { exact: true }).click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'PROPS_Revert' }).click()
  await vi.waitFor(() => expect(edits().at(-1)?.edit).toEqual({ kind: 'Revert', path: 'HP' }))
})

test('decorations: hints, references and parts of an editor', async () => {
  defineParts({ 'test/part': () => import('./CustomPart.svelte') })
  const onnavigate = vi.fn()
  const { page, edits } = await setup(
    [
      {
        path: 'Ref',
        widget: number,
        value: ['5'],
        decorations: [
          { kind: 'Hint', text: 'a hint' },
          { kind: 'Reference', text: 'Row 5', command: 'param/select/5' },
        ],
      },
      { path: 'Curve', widget: { kind: 'Custom', name: 'test/part', data: { word: 'custom' } }, value: ['c'] },
      { path: 'Other', widget: { kind: 'Custom', name: 'test/none', data: null }, value: ['c'] },
    ],
    { onnavigate },
  )
  await expect.element(page.getByText('a hint')).toBeVisible()
  await page.getByRole('button', { name: 'Row 5' }).click()
  expect(onnavigate).toHaveBeenCalledExactlyOnceWith('param/select/5')
  await page.getByRole('button', { name: 'custom Curve c' }).click()
  await vi.waitFor(() => expect(edits().at(-1)?.edit).toEqual({ kind: 'Set', path: 'Curve', text: ['custom'] }))
  await expect.element(page.getByText('PROPS_Unknown_Part')).toBeVisible()
})

test('what a value leads to: labels, links, and entries of the menu', async () => {
  const onnavigate = vi.fn()
  const link = { kind: 'Effect' }
  const { page, mock, edits, field } = await setup(
    [
      {
        path: 'Ref',
        widget: number,
        value: ['5'],
        decorations: [
          { kind: 'Label', text: '<Npc', active: true },
          { kind: 'Label', text: '!Bullet>', active: false },
          { kind: 'Reference', text: 'Row 5', command: 'param/select/-1/Npc/5', newView: 'param/select/new/Npc/5' },
          { kind: 'Menu', label: 'Go to Row 5', command: 'param/select/-1/Npc/5' },
          { kind: 'Pick', label: 'Pick', link },
        ],
      },
      {
        path: 'Lost',
        widget: number,
        value: ['7'],
        decorations: [
          { kind: 'Reference', text: '---', tip: 'no such script', command: null },
          { kind: 'Menu', label: 'No such script', command: null },
          { kind: 'Search', label: 'Search everything', link, id: 7 },
        ],
      },
    ],
    { onnavigate },
  )
  await expect.element(page.getByText('<Npc')).toBeVisible()
  await expect.element(page.getByText('!Bullet>')).toBeVisible()
  await expect.element(page.getByRole('button', { name: '---' })).not.toBeInTheDocument()
  const name = (text: string) => page.getByText(text, { exact: true })

  // The link, and the value itself with Ctrl
  await page.getByRole('button', { name: 'Row 5' }).click()
  await page.getByRole('button', { name: 'Row 5' }).click({ modifiers: ['Control', 'Shift'] })
  await field('Ref').click({ modifiers: ['Control'] })
  await field('Ref').click({ modifiers: ['Control', 'Shift'] })
  await field('Lost').click({ modifiers: ['Control'] })
  await field('Ref').click()
  const [here, there] = ['param/select/-1/Npc/5', 'param/select/new/Npc/5']
  expect(onnavigate.mock.calls.flat()).toEqual([here, there, here, there])

  await name('Ref').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Go to Row 5' }).click()
  await vi.waitFor(() => expect(onnavigate).toHaveBeenCalledTimes(5))
  await name('Ref').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Pick' }).click()
  await page.getByRole('option', { name: '12: Smoke' }).click()
  await vi.waitFor(() => expect(edits().at(-1)?.edit).toEqual({ kind: 'Set', path: 'Ref', text: ['12'] }))
  await expect.element(field('Ref')).toHaveValue('12')

  await name('Lost').click({ button: 'right' })
  const nothing = page.getByRole('menuitem', { name: 'No such script' })
  await expect.element(nothing).toHaveAttribute('aria-disabled', 'true')
  await page.getByRole('menuitem', { name: 'Search everything' }).click()
  await vi.waitFor(() => expect(onnavigate).toHaveBeenLastCalledWith('esd/select/all/t7'))
  expect(mock.calls.find((call) => call.name === 'references/search')?.args).toEqual({ link, id: 7 })
})

test('only the rows on screen exist, and the one that is edited', async () => {
  const rows = Array.from({ length: 2000 }, (_, at) => ({ path: `F${at}`, widget: text, value: [String(at)] }))
  const { page, field, edits } = await setup(rows, { frozen: (row) => row.path === 'F0' })
  await expect.element(field('F1')).toBeVisible()
  expect(page.getByRole('textbox').elements().length).toBeLessThan(60)
  await field('F2').fill('typed')
  expect(page.component.reveal('F1500')).toBe(true)
  await expect.element(field('F1500')).toBeVisible()
  await expect.element(field('F0')).toBeVisible()
  await expect.element(field('F2')).toHaveValue('typed')
  await expect.element(field('F9')).not.toBeInTheDocument()
  await field('F1500').click()
  await vi.waitFor(() => expect(edits().at(-1)?.edit).toMatchObject({ path: 'F2', text: ['typed'] }))
  expect(page.component.reveal('F9999')).toBe(false)
})

test('a target that is gone, and one that comes back', async () => {
  const onclose = vi.fn()
  const { page, field, fake, change } = await setup([{ path: 'HP', widget: number, value: ['10'] }], { onclose })
  await expect.element(field('HP')).toBeVisible()
  const rows = fake.objects[1]!
  delete fake.objects[1]
  change()
  await expect.element(page.getByText('PROPS_Gone')).toBeVisible()
  expect(onclose).toHaveBeenCalledOnce()
  // Undo gives it the same id back
  fake.objects[1] = rows
  change()
  await expect.element(field('HP')).toHaveValue('10')
  page.component.select()
  await expect.element(page.getByText('PROPS_Nothing_Selected')).toBeVisible()
  expect(onclose).toHaveBeenCalledOnce()
})

test('a change in its view asks again', async () => {
  const { mock, field, fake } = await setup([{ path: 'HP', widget: number, value: ['10'] }])
  await expect.element(field('HP')).toBeVisible()
  fake.objects[1] = [{ path: 'MP', widget: number, value: ['1'] }]
  mock.emit({ kind: 'view-changed', project: 1, editor: 'test', view: 0, change: 'Filter' })
  await expect.element(field('MP')).toBeVisible()
})

test('the end of a drag waits for the live value before it', async () => {
  const finished: string[] = []
  const waiting: (() => void)[] = []
  const call = (command: string) =>
    new Promise<void>((resolve) => {
      const done = () => {
        finished.push(command)
        resolve()
      }
      if (command === 'props/live') waiting.push(done)
      else done()
    })
  const edits = new GridEdits({ call } as unknown as ProjectApi, () => undefined)
  const place = { path: 'HP', target: {}, history: {} } as unknown as Place
  for (const phase of ['done', 'cancel'] as const) {
    const live = edits.step(1, place, 0, 'live')
    const end = edits.step(2, place, 0, phase)
    await new Promise((resolve) => setTimeout(resolve, 20))
    expect(finished).toEqual([])
    waiting.pop()!()
    await Promise.all([live, end])
    expect(finished.splice(0)).toEqual(['props/live', phase === 'done' ? 'props/edit' : 'live/cancel'])
  }
})
