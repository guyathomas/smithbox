import type { Component } from 'svelte'
import { expect, test } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type {
  MapAiThreadsState,
  MapEntryListState,
  MapListFileKind,
  MapPartTokensState,
} from '../../../bindings/ed-maptools/list_files'
import Panel from '../Panel.test.svelte'
import { sharedOf } from '../ui/shared.svelte'
import AiThreads from './AiThreads.svelte'
import MapLists from './MapLists.svelte'

setTexts({
  MAPLST_Entries_Count: 'Entries {0}',
  MAPLST_Column_Slot: 'Slot {0}',
  MAPLST_Not_In_Range: 'From 0 to {0}',
  MAPLST_Known_Block: 'Block {0}',
  MAPLST_Load_To_Generate: 'Load {0}',
})

const entries: MapEntryListState = {
  path: 'map/e1',
  name: 'e1',
  unsaved: true,
  error: null,
  count: null,
  map: 'm10_00_00_00',
  alias: '',
  owner: ['It belongs to start'],
  object: 12,
}
const tokens: MapPartTokensState = {
  path: 'map/tokens',
  unsaved: false,
  error: null,
  list: { map: 'm01', alias: '', count: 2, hasMap: true, enemies: { count: 1, same: false } },
}
const threads: MapAiThreadsState = {
  mission: 10,
  path: 'map/0010',
  unsaved: true,
  error: null,
  rows: 1,
  maps: [{ map: 'm01', alias: '', block: 8, rows: 1, enemies: { count: 3, missing: 2, past: 0 } }],
}

let project = 2000
async function setup(of: Component<Record<string, never>>, more: MockHandlers = {}) {
  await screen.viewport(900, 1200)
  const lists = fakeLists({
    'map/load-list': [
      { id: 0, cells: ['1', 'comment', '', '# Maps'] },
      { id: 1, cells: ['2', 'entry', 'map:/a', '# x'] },
      { id: 2, cells: ['3', 'disabled', '', '#map:/b'] },
    ],
    'map/entry-lists': [
      { id: 0, cells: ['e1', 'm10_00_00_00', '*', 'map/e1'], selected: true },
      { id: 1, cells: ['i2', '', '', 'map/i2'] },
    ],
    'map/entry-lists/entries': [{ id: 0, cells: ['0', 'chr:/c1', '00000007', '07', 'copied', 'i2'] }],
    'map/part-tokens/lists': [{ id: 0, cells: ['m01', '', '', 'differs'], selected: true }],
    'map/part-tokens/entries': [
      { id: 0, cells: ['0', '5', 'arms', '', 'c1', '6', '20'] },
      { id: 1, cells: ['1', '9', '', 'none', '', '', ''] },
    ],
    'map/ai-threads/missions': [{ id: 10, cells: ['0010', 'first', '*', ''], selected: true }],
    'map/ai-threads/entries': [{ id: 0, cells: ['m01', '0', '1', '2', '3', 'c1', '20'] }],
  })
  const nothing = () => null
  let isOpen = false
  const mock = mockBackend({
    ...lists.handlers,
    'map/list-files/kinds': () => ['LoadLists', 'EntryLists', 'PartTokens', 'AiThreads'] satisfies MapListFileKind[],
    'map/list-files/open': ({ kind }) => {
      isOpen ||= kind === 'EntryLists'
      return null
    },
    'map/list-files/save': () => ({ saved: 1, failed: [] }) as never,
    'map/list-files/revert': nothing,
    'map/load-lists/files': () => [
      { path: 'map/one', unsaved: false, error: null },
      { path: 'other/two', unsaved: true, error: null },
    ],
    'map/load-lists/text': () => '# Maps\nmap:/a',
    'map/load-lists/edit': nothing,
    'map/entry-lists/state': () => ({ ...entries, count: isOpen ? 1 : null }),
    'map/entry-lists/add': () => 'Added it',
    'map/entry-lists/copy': nothing,
    'map/entry-lists/delete': nothing,
    'map/part-tokens/state': () => tokens,
    'map/part-tokens/add': () => 'Added a list',
    'map/part-tokens/edit': nothing,
    'map/ai-threads/state': () => threads,
    'map/ai-threads/block': ({ map }) => (map === 'm02' ? 16 : null),
    'map/ai-threads/add': nothing,
    'map/ai-threads/edit': nothing,
    'map/select': nothing,
    ...more,
  })
  const own = ++project
  const page = await render(Panel, { of, project: own })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  const field = (name: string) => page.getByRole('textbox', { name, exact: true })
  const tab = (name: string) => page.getByRole('tab', { name, exact: true }).click()
  const type = async (name: string, text: string) => {
    await field(name).fill(text)
    await userEvent.keyboard('{Enter}')
  }
  return { page, sent, button, field, tab, type, project: own }
}

test('the lines of a load list are edited, and the file as text', async () => {
  const { page, sent, button, field, tab, type } = await setup(MapLists)
  await expect.element(field('MAPLST_Column_Path: 2')).toHaveValue('map:/a')
  expect(sent('map/list-files/open')[0]).toEqual({ kind: 'LoadLists', path: null })
  // A comment has no path
  await expect.element(field('MAPLST_Column_Path: 1')).not.toBeInTheDocument()
  await expect.element(button('MAPLST_Save')).toBeDisabled()
  await type('MAPLST_Column_Path: 2', 'map:/c')
  await page.getByRole('checkbox', { name: 'MAPLST_Column_Loaded: 3' }).click()
  await button('MAPLST_Add_Comment').click()
  const edits = sent('map/load-lists/edit').map((args) => (args as { edit: unknown }).edit)
  expect(edits).toEqual([
    { kind: 'Path', line: 1, text: 'map:/c' },
    { kind: 'Enable', line: 2, enabled: true },
    { kind: 'Insert', at: null, what: 'Comment' },
  ])

  await page
    .getByRole('option')
    .nth(1)
    .click({ button: 'right', position: { x: 4, y: 8 } })
  await screen.getByRole('menuitem', { name: 'MAPLST_Insert_Below' }).click()
  await expect
    .poll(() => sent('map/load-lists/edit').at(-1))
    .toEqual({ view: 0, path: 'map/one', edit: { kind: 'Insert', at: 2, what: 'Entry' } })

  await page.getByRole('combobox', { name: /^MAPLST_File/ }).click()
  await screen.getByRole('option', { name: 'other/two *' }).click()
  await button('MAPLST_Revert').click()
  await expect.poll(() => sent('map/list-files/revert')).toEqual([{ kind: 'LoadLists', path: 'other/two' }])
  await tab('MAPLST_Raw_Text')
  const text = page.getByRole('textbox', { name: 'MAPLST_Raw_Text' })
  await expect.poll(() => text.element().textContent).toBe('# Mapsmap:/a')
})

test('an entry list is read when it is picked, and gets entries', async () => {
  const { page, sent, button, tab, type, project } = await setup(MapLists)
  await tab('MAP_EntryFileLists_Header')
  await expect.element(page.getByText('Entries 1')).toBeVisible()
  expect(sent('map/list-files/open')).toContainEqual({ kind: 'EntryLists', path: 'map/e1' })
  await button('MAPLST_Select_Owner').click()
  await expect.poll(() => sharedOf(project).wanted[0]).toEqual({ object: 12 })

  await type('MAPLST_Column_Path', 'chr:/c2')
  await button('MAPLST_Add_Entry').click()
  await expect.element(page.getByRole('status')).toHaveTextContent('Added it')
  expect(sent('map/entry-lists/add')).toEqual([{ view: 0, path: 'map/e1', entry: 'chr:/c2', blank: false }])
  await type('MAPLST_New_List', 'e2')
  await button('MAPLST_Copy_List').click()
  await expect.poll(() => sent('map/entry-lists/copy')).toEqual([{ view: 0, path: 'map/e1', name: 'e2' }])

  await page.getByText('chr:/c1').click({ button: 'right' })
  await screen.getByRole('menuitem', { name: 'MAPLST_Delete' }).click()
  await expect.poll(() => sent('map/entry-lists/delete')).toEqual([{ view: 0, path: 'map/e1', entry: 0 }])
})

test('a path without a known hash stays in the field', async () => {
  const refused = () => {
    throw new ApiError({ code: 'Refused', message: 'Nobody has it', details: null })
  }
  const { button, field, tab, type } = await setup(MapLists, { 'map/entry-lists/add': refused })
  await tab('MAP_EntryFileLists_Header')
  await type('MAPLST_Column_Path', 'chr:/c2')
  await button('MAPLST_Add_Entry').click()
  await expect.element(field('MAPLST_Column_Path')).toHaveValue('chr:/c2')
})

test('part tokens are compared with the enemies of the map', async () => {
  const { page, sent, button, field, tab, type } = await setup(MapLists)
  await tab('MAP_PartTokenLists_Header')
  await expect.element(page.getByText('MAPLST_No_Row')).toBeVisible()
  await expect.element(page.getByText('MAPLST_No_Enemy')).toBeVisible()
  await button('c1').click()
  await expect.poll(() => sent('map/select')).toEqual([{ view: 0, objects: [20], mode: 'Replace' }])
  await type('MAPLST_Column_Id: 1', '1.5')
  await expect.element(field('MAPLST_Column_Id: 1')).toHaveAttribute('aria-invalid', 'true')
  await type('MAPLST_Column_Id: 1', '-7')
  await button('MAPLST_From_Map').click()
  expect(sent('map/part-tokens/edit')).toEqual([
    { view: 0, map: 'm01', edit: { kind: 'Set', entry: 1, id: -7 } },
    { view: 0, map: 'm01', edit: { kind: 'FromMap' } },
  ])
  await type('MAPLST_Add_List', 'm02')
  await button('MAPLST_Add_List').click()
  await expect.element(page.getByRole('status')).toHaveTextContent('Added a list')
})

test('the rows of a mission are made and edited', async () => {
  const { page, sent, button, field, type } = await setup(AiThreads)
  await expect.element(page.getByText('0x08')).toBeVisible()
  await button('MAPLST_Generate').click()
  await type('Slot 6: 0', '6')
  await expect.element(page.getByText('From 0 to 5')).toBeInTheDocument()
  await type('Slot 6: 0', '4')
  await type('MAPLST_Column_Index: 0', '9')
  const edits = () => sent('map/ai-threads/edit').map((args) => (args as { edit: unknown }).edit)
  expect(edits()).toEqual([
    { kind: 'Generate' },
    { kind: 'Slot', row: 0, of: 'Six', slot: 4 },
    { kind: 'Index', row: 0, index: 9 },
  ])

  // The place of a map is only asked for when no file has it
  await type('MAPLST_Column_Map', 'm02')
  await expect.element(page.getByText('Block 0x10')).toBeVisible()
  await button('MAPLST_Add_Map').click()
  await expect.poll(() => edits().at(-1)).toEqual({ kind: 'AddMap', map: 'm02', block: 16 })
  await type('MAPLST_Column_Map', 'm03')
  await type('MAPLST_Column_Block', '20')
  await button('MAPLST_Add_Map').click()
  await expect.poll(() => edits().at(-1)).toEqual({ kind: 'AddMap', map: 'm03', block: 20 })
  await button('MAPLST_Remove_Map: m01').click()
  await expect.poll(() => edits().at(-1)).toEqual({ kind: 'RemoveMap', map: 'm01' })
  await expect.element(field('MAPLST_Column_Map')).toHaveValue('')
})

test('rows can only be made when the maps are loaded', async () => {
  const maps = [{ ...threads.maps[0]!, enemies: null }]
  const { page, button } = await setup(AiThreads, { 'map/ai-threads/state': () => ({ ...threads, maps }) })
  await expect.element(page.getByText('Load m01')).toBeVisible()
  await expect.element(button('MAPLST_Generate')).toBeDisabled()
})
