import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { MapDataCategories, MapDataInfo, MapDataOverview, MapDataPlace } from '../../bindings/ed-map/page'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import Panel from './Panel.test.svelte'
import Data from './ui/data/Data.svelte'
import './ui/panels'

setTexts({
  MAPDAT_Column_Down: 'Move {0} down',
  MAPDAT_Column_Hide: 'Hide {0}',
  MAPDAT_Overview_Gap: '{0} to {1} ({2} free)',
  MAPDAT_Overview_Variation_No_Lots: 'Variation {0}: {1}, no lots',
  MAPDAT_Overview_Random_Row: '{0}: {1}, {2}%',
  MAPDAT_Used_By: 'Used by {0}',
})

const categories: MapDataCategories = {
  map: 9,
  name: 'm10_00_00_00',
  categories: [
    { name: 'Part', count: 1200 },
    { name: 'Light', count: 0 },
  ],
  types: null,
}
const info: MapDataInfo = {
  map: 9,
  typeName: 'SoulsFormats.MSBE+Part+Enemy',
  isObjects: true,
  create: { kind: 'Part', class: 'Enemy' },
  columns: [
    { path: 'EntityID', title: 'EntityID' },
    { path: 'Unk1.CharaInitID', title: 'CharaInitID' },
  ],
  isCustom: false,
  sample: 'c1000_9000',
  count: 2,
  isCompared: false,
}
const overview: MapDataOverview = {
  map: 9,
  parts: 1200,
  regions: 2,
  events: 3,
  models: 4,
  added: null,
  modified: null,
  errors: 0,
  warnings: 1,
  problems: [{ object: 20, text: 'c1000_9000: wrong' }],
  placement: {
    parts: 3,
    always: 1,
    variations: [{ variation: 2, parts: 1, lots: 0 }],
    random: [{ row: 7, parts: 1, slots: 40 }],
  },
  ids: 2,
  firstId: 1000,
  lastId: 1005,
  gaps: [{ from: 1001, to: 1004 }],
  unusedModels: 0,
  unused: [],
  mostUsed: [],
}
const changes = { docs: [], ids: 'All' as const, reveal: null, version: 1 }
const nothing = () => null

let project = 1700
async function setup(more: MockHandlers = {}, settings: object = {}) {
  await screen.viewport(1100, 750)
  const lists = fakeLists({
    'map/data/entries': [
      { id: 20, cells: ['0', 'c1000_9000', 'Ape', 'Warning', '2', 'one\ntwo', '1', 'treasure', '1000', '1000', '-1'] },
      { id: 21, cells: ['1', 'c1000_9001', '', '', '0', '', '0', '', '', '0', '5'] },
    ],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'map/data/categories': ({ category }) => ({
      ...categories,
      types: category === 'Part' ? [{ name: 'Enemy', count: 2 }] : null,
    }),
    'map/data/place': () => null,
    'map/data/info': () => info,
    'map/data/overview': () => overview,
    'map/data/fields': () => [
      { path: 'EntityID', name: null, value: '1000' },
      { path: 'NPCParamID', name: 'NPC Param ID', value: '10' },
    ],
    'map/data/value': () => '1000',
    'map/data/set': nothing,
    'map/select': nothing,
    'map/object/create': () => changes,
    'map/vanilla/read': () => true,
    'settings/get': () => ({
      MapDataEditor_CategoryView_Display_Empty_Base_Categories: true,
      MapDataEditor_CategoryView_Display_Empty_Sub_Categories: true,
      MapDataEditor_EntryView_Follow_Selection: true,
      MapDataEditor_EntryView_Columns: { other: ['A'] },
      ...settings,
    }),
    'settings/set': nothing,
    'platform/write-clipboard': nothing,
    ...more,
  })
  const id = project++
  render(Panel, { of: Data, project: id })
  const sent = (name: string) =>
    mock.calls.filter((call) => call.name === name).map(({ args }) => args as Record<string, unknown>)
  const last = (name: string) => sent(name).at(-1)
  return { mock, id, sent, last }
}
const button = (name: string | RegExp) => screen.getByRole('button', { name })
async function openTable() {
  await button(/^Part/).click()
  await button(/^Enemy/).click()
  await expect.element(screen.getByText('c1000_9000')).toBeVisible()
}

test('a category with types shows them, and one without is a table at once', async () => {
  const { last } = await setup()
  await expect.element(screen.getByText('c1000_9000: wrong')).toBeVisible()
  await expect.element(button(/^Part 1,200/)).toBeVisible()
  await button(/^Part/).click()
  // Nothing is chosen yet
  await expect.element(button(/^Enemy/)).toBeVisible()
  await expect.element(screen.getByText('c1000_9000: wrong')).toBeVisible()
  await button(/^Enemy/).click()
  await expect.element(screen.getByText('c1000_9000')).toBeVisible()
  expect(last('map/data/info')).toEqual({ view: 0, category: 'Part', name: 'Enemy' })
  await button(/^Light/).click()
  await vi.waitFor(() => expect(last('map/data/info')).toEqual({ view: 0, category: 'Light', name: null }))
})

test('a title sorts the table, and once more the other way round', async () => {
  const { sent } = await setup()
  await openTable()
  const lists = () => [...sent('list/open'), ...sent('list/refresh')]
  const sorts = () =>
    lists().map(({ args }) => {
      const { sort, descending } = args as { sort: string; descending: boolean }
      return `${sort} ${descending}`
    })
  await button('CharaInitID').click()
  await vi.waitFor(() => expect(sorts().at(-1)).toBe('Unk1.CharaInitID false'))
  await button('CharaInitID').click()
  await vi.waitFor(() => expect(sorts().at(-1)).toBe('Unk1.CharaInitID true'))
  await button('MAPDAT_Only_Issues').click()
  await vi.waitFor(() => expect(lists().at(-1)?.args).toMatchObject({ onlyIssues: true }))
})

test('a cell is edited after a double click, when it is left', async () => {
  const { sent, last } = await setup()
  await openTable()
  await screen.getByText('1000', { exact: true }).dblClick()
  const input = screen.getByRole('textbox', { name: 'EntityID' })
  await expect.element(input).toHaveFocus()
  await input.fill('12')
  await userEvent.keyboard('{Escape}')
  expect(sent('map/data/set')).toEqual([])
  await expect.element(input).not.toBeInTheDocument()

  await screen.getByText('1000', { exact: true }).dblClick()
  await input.fill('13')
  await button('CharaInitID').click()
  await vi.waitFor(() =>
    expect(last('map/data/set')).toEqual({
      view: 0,
      category: 'Part',
      name: 'Enemy',
      object: 20,
      path: 'EntityID',
      text: '13',
    }),
  )
})

test('columns are kept for the type', async () => {
  const { last } = await setup()
  await openTable()
  await button('MAPDAT_Columns').click()
  await screen.getByRole('checkbox', { name: /NPC Param ID/ }).click()
  const set = (columns: string[]) => ({
    values: { MapDataEditor_EntryView_Columns: { other: ['A'], 'SoulsFormats.MSBE+Part+Enemy': columns } },
  })
  await vi.waitFor(() =>
    expect(last('settings/set')).toMatchObject(set(['EntityID', 'Unk1.CharaInitID', 'NPCParamID'])),
  )
  await button('Move EntityID down').click()
  await vi.waitFor(() => expect(last('settings/set')).toMatchObject(set(['Unk1.CharaInitID', 'EntityID'])))
  await button('Hide EntityID').click()
  await vi.waitFor(() => expect(last('settings/set')).toMatchObject(set(['Unk1.CharaInitID'])))
})

test('the table follows an object that is selected elsewhere', async () => {
  let place: MapDataPlace | null = null
  const { mock, id, last } = await setup({ 'map/data/place': () => place })
  await expect.element(screen.getByText('c1000_9000: wrong')).toBeVisible()
  place = { map: 9, object: 21, choice: { category: 'Part', name: 'Enemy' } }
  mock.emit({ kind: 'view-changed', project: id, editor: 'map', view: 0, change: 'Selection' })
  await expect.element(screen.getByText('c1000_9001')).toBeVisible()
  expect(last('map/data/info')).toMatchObject({ category: 'Part', name: 'Enemy' })
  // The user goes on, and the same object doesn't bring them back
  await button(/^Light/).click()
  mock.emit({ kind: 'view-changed', project: id, editor: 'map', view: 0, change: 'Selection' })
  await vi.waitFor(() => expect(last('map/data/info')).toMatchObject({ category: 'Light' }))
})

test('the menu copies, and a new entry is of the type', async () => {
  const { last } = await setup()
  await openTable()
  await screen.getByText('c1000_9000').click({ button: 'right' })
  await screen.getByRole('menuitem', { name: 'MAPDAT_Copy_ID' }).click()
  await vi.waitFor(() => expect(last('platform/write-clipboard')).toBe('1000'))
  await button('MAPDAT_New').click()
  await vi.waitFor(() =>
    expect(last('map/object/create')).toEqual({ map: 9, kind: 'Part', class: 'Enemy', fields: [], at: null }),
  )
})

test('the overview leads to what it names', async () => {
  const { last } = await setup()
  await screen.getByText('1001 to 1004 (4 free)').click()
  await vi.waitFor(() => expect(last('platform/write-clipboard')).toBe('1001'))
  await expect.element(screen.getByText('Variation 2: 1, no lots')).toBeVisible()
  await expect.element(screen.getByText('7: 1, 40%')).toBeVisible()
  await screen.getByText('c1000_9000: wrong').click()
  await vi.waitFor(() => expect(last('map/select')).toEqual({ view: 0, objects: [20], mode: 'Replace' }))
})
