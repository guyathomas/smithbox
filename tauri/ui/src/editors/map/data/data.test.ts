import { expect, test } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { DataInfo, DataRow, DataTable, Overview } from '../../../bindings/ed-map/data'
import Panel from '../Panel.test.svelte'
import Data from './Data.svelte'

setTexts({
  MAP_Table_Edit: '{0} of {1}',
  MAP_Table_Sort: 'Sort by {0}',
  MAP_Table_New: 'New {0}',
  MAP_Table_Later: 'Move {0} right',
  MAP_Table_RemoveColumn: 'Hide {0}',
  MAP_Table_ChangeCounts: '{0} added and {1} modified',
  MAP_Table_NextId: 'Next ID {0}',
  MAP_Table_Gap: '{0} to {1} ({2} free)',
  MAP_Table_GapOne: '{0} (1 free)',
  MAP_Table_Variation: 'Variation {0}',
  MAP_Table_Random: 'Random appearance row {0}',
  MAP_Table_Slots: '{0}%',
})

const enemy = { kind: 'Part', name: 'Enemy' } as const
const info: DataInfo = {
  map: 9,
  name: 'm10_00_00_00',
  alias: 'Town',
  groups: [
    { kind: 'Part', count: 1200, types: [{ name: 'Enemy', count: 2, create: true }] },
    { kind: 'Light', count: 0, types: [{ name: 'Light', count: 0, create: false }] },
  ],
  selected: [],
  follow: null,
  needsVanilla: false,
}
const table: DataTable = {
  key: 'SoulsFormats.MSBE+Part+Enemy',
  columns: ['EntityID', 'Unk1.CharaInitID'],
  available: ['EntityID', 'Unk1.CharaInitID', 'NPCParamID'],
  custom: false,
  selected: [],
  total: 2,
  start: 0,
  rows: [20, 21].map<DataRow>((object, index) => ({
    object,
    index,
    name: 'c1000_900' + index,
    alias: index === 0 ? 'Ape' : '',
    entityId: String(1000 + index),
    issues: index === 0 ? ['Wrong'] : [],
    error: false,
    usedBy: 1,
    status: 'Unchanged',
    cells: [
      { value: String(1000 + index), editable: true },
      { value: '-1', editable: true },
    ],
  })),
}
const overview: Overview = {
  errors: 0,
  warnings: 1,
  issues: [
    {
      object: 20,
      map: info.name,
      severity: 'Warning',
      kind: 'DuplicateEntityID',
      path: null,
      message: 'c1000_9000: wrong',
    },
  ],
  placed: 3,
  always: 1,
  variations: [{ variation: 2, parts: 1, lots: 0 }],
  randomRows: [{ row: 7, parts: 1, slots: 40 }],
  uniqueIds: 3,
  minimum: '1000',
  maximum: '1007',
  gaps: [
    ['1001', '1004'],
    ['1006', '1006'],
  ],
  unused: [],
  mostUsed: [],
  changes: [
    { object: 20, name: 'c1000_9000', status: 'Added' },
    { object: 21, name: 'c1000_9001', status: 'Modified' },
  ],
  removed: 0,
}

let project = 1700
async function setup(more: MockHandlers = {}) {
  await screen.viewport(1100, 760)
  const mock = mockBackend({
    'map/data/info': () => info,
    'map/data/table': () => table,
    'map/data/overview': () => overview,
    'map/data/set': () => null,
    'map/select': () => null,
    'map/object/create': () => null,
    'map/object/copied': () => ({ count: 0, text: '', maps: [], open: [] }),
    'map/object/copy': () => ({ count: 1, text: 'Ape', maps: [info.name], open: [info.map] }),
    'map/object/duplicate': () => null,
    'map/object/reorder': () => null,
    'map/object/broken-references': () => ({ question: null, references: [] }),
    'map/object/delete': () => null,
    'settings/get': () => ({
      MapDataEditor_CategoryView_Display_Empty_Base_Categories: true,
      MapDataEditor_CategoryView_Display_Empty_Sub_Categories: true,
      MapDataEditor_EntryView_Follow_Selection: true,
      MapDataEditor_EntryView_Columns: { other: ['A'] },
    }),
    'settings/set': () => null,
    'platform/write-clipboard': () => null,
    ...more,
  })
  const id = project++
  await render(Panel, { of: Data, project: id })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map(({ args }) => args)
  const select = () => mock.emit({ kind: 'view-changed', project: id, editor: 'map', view: 0, change: 'Selection' })
  return { sent, select }
}
const button = (name: string | RegExp) => screen.getByRole('button', { name })
const check = (name: string) => screen.getByRole('checkbox', { name })
const entityId = () => screen.getByRole('textbox', { name: 'EntityID of c1000_9000' })
async function openTable() {
  await button(/^Enemy/).click()
  await expect.element(entityId()).toHaveValue('1000')
}

test('the overview leads to the tables of the chosen category, including empty types', async () => {
  const { sent } = await setup()
  await expect.element(button('c1000_9000: wrong')).toBeVisible()
  expect(sent('map/data/table')).toEqual([])
  await openTable()
  expect(sent('map/data/table').at(-1)).toMatchObject({ view: 0, map: 9, class: enemy })
  await button(/^Light/).click()
  await expect.poll(() => sent('map/data/table').at(-1)).toMatchObject({ class: { kind: 'Light', name: 'Light' } })
  await expect.element(button('New Light')).not.toBeInTheDocument()
})

test('nested columns sort in both directions and return to file order with the issues filter', async () => {
  const { sent } = await setup()
  await openTable()
  for (const descending of [false, true]) {
    await button('Sort by Unk1.CharaInitID').click()
    await expect.poll(() => sent('map/data/table').at(-1)).toMatchObject({ sort: 'Unk1.CharaInitID', descending })
  }
  await button('Sort by Unk1.CharaInitID').click()
  await check('MAP_Table_Issues').click()
  await expect
    .poll(() => sent('map/data/table').at(-1))
    .toMatchObject({ sort: '', descending: false, issues: true, start: 0 })
})

test('Escape cancels an edit and leaving a cell commits to the original selection', async () => {
  let selected = [20, 21]
  const { sent, select } = await setup({ 'map/data/table': () => ({ ...table, selected }) })
  await openTable()
  const input = entityId()
  await input.dblClick()
  await input.fill('12')
  await userEvent.keyboard('{Escape}')
  await expect.element(input).toHaveValue('1000')
  expect(sent('map/data/set')).toEqual([])
  await input.dblClick()
  await input.fill('13')
  selected = [21]
  select()
  await expect.element(button('c1000_9000')).toHaveAttribute('aria-pressed', 'false')
  await button('Sort by Unk1.CharaInitID').click()
  await expect
    .poll(() => sent('map/data/set'))
    .toEqual([{ view: 0, map: 9, objects: [20, 21], path: 'EntityID', text: '13' }])
})

test('adding, moving and hiding columns keeps the latest settings for other types', async () => {
  let elsewhere = ['A']
  const { sent } = await setup({ 'settings/get': () => ({ MapDataEditor_EntryView_Columns: { other: elsewhere } }) })
  await openTable()
  await button('MAP_Table_Columns').click()
  await check('NPCParamID').click()
  await button('Move EntityID right').click()
  await button('Hide Unk1.CharaInitID').click()
  elsewhere = ['B']
  await button('KIT_Apply').click()
  await expect
    .poll(() => sent('settings/set'))
    .toEqual([
      { values: { MapDataEditor_EntryView_Columns: { other: ['B'], [table.key]: ['EntityID', 'NPCParamID'] } } },
    ])
})

test('a new selection reveals its row, and repeating it preserves a manual choice', async () => {
  let state = info
  const { sent, select } = await setup({ 'map/data/info': () => state })
  await expect.element(button('c1000_9000: wrong')).toBeVisible()
  const filter = screen.getByRole('textbox', { name: 'MAP_Table_FindCategory' })
  await filter.fill('Light')
  await expect.element(button(/^Enemy/)).not.toBeInTheDocument()
  state = { ...info, selected: [21], follow: enemy }
  select()
  await expect.element(button('c1000_9001')).toBeVisible()
  await expect.element(filter).toHaveValue('')
  await expect.element(button(/^Enemy/)).toHaveAttribute('aria-pressed', 'true')
  expect(sent('map/data/table').at(-1)).toMatchObject({ class: enemy, follow: 21 })
  await button(/^Light/).click()
  await expect.poll(() => sent('map/data/table').at(-1)).toMatchObject({ class: { kind: 'Light' }, follow: null })
  const requests = sent('map/data/table').length
  select()
  await expect.poll(() => sent('map/data/table').length).toBeGreaterThan(requests)
  await expect.element(button(/^Light/)).toHaveAttribute('aria-pressed', 'true')
})

test('the row menu copies its entity ID and the table creates the selected type', async () => {
  const { sent } = await setup()
  await openTable()
  await button('c1000_9000').click({ button: 'right' })
  await screen.getByRole('menuitem', { name: 'MAP_Table_CopyId' }).click()
  await expect.poll(() => sent('platform/write-clipboard')).toEqual(['1000'])
  expect(sent('map/select')).toEqual([{ view: 0, objects: [20], mode: 'Replace' }])
  await button('New Enemy').click()
  await expect
    .poll(() => sent('map/object/create'))
    .toEqual([{ map: 9, kind: 'Part', class: 'Enemy', fields: [], at: null }])
})

test('an unused range copies its first free ID, and a warning selects the affected object', async () => {
  const { sent } = await setup()
  await expect.element(screen.getByText('Next ID 1008')).toBeVisible()
  await expect.element(screen.getByText('1 added and 1 modified')).toBeVisible()
  await button('1001 to 1004 (4 free)').click()
  await button('1006 (1 free)').click()
  await expect.poll(() => sent('platform/write-clipboard')).toEqual(['1001', '1006'])
  await expect.element(screen.getByText(/^Variation 2/)).toBeVisible()
  await expect.element(screen.getByText('MAP_Table_NoLots')).toBeVisible()
  await expect.element(screen.getByText(/^Random appearance row 7/)).toBeVisible()
  await expect.element(screen.getByText('40%')).toBeVisible()
  await button('c1000_9000: wrong').click()
  await expect.poll(() => sent('map/select')).toEqual([{ view: 0, objects: [20], mode: 'Replace' }])
})

test('object actions use the rows selected when the menu opened', async () => {
  let selected = [20, 21]
  const { sent, select } = await setup({ 'map/data/table': () => ({ ...table, selected }) })
  await openTable()
  const row = button('c1000_9000')
  const item = (name: string) => screen.getByRole('menuitem', { name, exact: true })
  await row.click({ button: 'right' })
  await item('MAP_Actions_Reorder_Down').click()
  await expect.poll(() => sent('map/object/reorder')).toEqual([{ objects: [20, 21], direction: 'down' }])
  await row.click({ button: 'right' })
  await item('MAP_Actions_Duplicate').click()
  await expect
    .poll(() => sent('map/object/duplicate'))
    .toEqual([{ objects: [20, 21], map: null, node: null, group: false }])
  await row.click({ button: 'right' })
  selected = [21]
  select()
  await expect.element(row).toHaveAttribute('aria-pressed', 'false')
  await item('MAP_Actions_Delete').click()
  await expect.poll(() => sent('map/object/delete')).toEqual([{ objects: [20, 21], clearReferences: false }])
  await row.click({ button: 'right' })
  await item('MAP_Viewport_Context_Copy').click()
  await expect.poll(() => sent('map/object/copy')).toEqual([{ objects: [20] }])
  await row.click({ button: 'right' })
  await item('MAP_Table_EditField').click()
  await item('EntityID').click()
  await expect.element(entityId()).toHaveFocus()
})

test('category search supports exact matches and arrow keys choose the adjacent table', async () => {
  await setup()
  const filter = screen.getByRole('textbox', { name: 'MAP_Table_FindCategory' })
  await filter.fill('enem')
  await expect.element(button(/^Light/)).not.toBeInTheDocument()
  await expect.element(button(/^Enemy/)).toBeVisible()
  await check('KIT_Exact').click()
  await expect.element(button(/^Enemy/)).not.toBeInTheDocument()
  await filter.fill('')
  await openTable()
  await userEvent.keyboard('{ArrowDown}')
  await expect.element(button(/^Light/)).toHaveAttribute('aria-pressed', 'true')
  await userEvent.keyboard('{ArrowUp}')
  await expect.element(button(/^Enemy/)).toHaveAttribute('aria-pressed', 'true')
})
