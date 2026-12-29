import { expect, test } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { ListKind, ListPage } from '../../../bindings/ed-maptools/lists'
import Panel from '../../map/Panel.test.svelte'
import { sharedOf } from '../../map/ui/shared.svelte'
import Entry from './Entry.svelte'
import Load from './Load.svelte'
import Threads from './Threads.svelte'
import Tokens from './Tokens.svelte'

setTexts({
  MAP_FileTool_File: 'File',
  MAP_FileTool_Entries: 'Entries ({0})',
  MAP_FileTool_Slot: 'Slot {0}',
  MAP_FileTool_Copied: 'Copied from {0}',
  MAP_FileTool_Number: 'Between {0} and {1}',
  MAPLST_Known_Block: 'Block {0}',
  MAPLST_Load_To_Generate: 'Load {0} to generate rows',
  MAPLST_Enemies: '{0} enemies, {1} missing, {2} extra',
  MAPLST_Save_All: 'Save all ({0})',
  MAPLST_Revert_All: 'Revert all ({0})',
})

const map = 'm01_00_00_00'
const enemy = { doc: 12, view: 0, id: 42, name: 'c0001' }
const mission = { map, alias: 'town', block: 8, count: 1, loaded: 3, matches: false, missing: 2, past: 0 }
const target = { doc: 4, version: 9 }
const base: ListPage = {
  ...target,
  dirty: true,
  new: false,
  requested_map: null,
  owner: null,
  maps: [],
  rows: [],
  total: 1,
  text: null,
  default_path: null,
}
const states: Record<ListKind, ListPage> = {
  Load: {
    ...base,
    text: 'map:/a\n',
    default_path: 'map:/MapStudio/',
    rows: [{ kind: 'Load', row: 0, path: 'map:/a', comment: '', enabled: true }],
  },
  Entry: {
    ...base,
    owner: { map, alias: 'town', loaded: true, object: enemy, invasion: null, assumed: false, default: false },
    rows: [{ kind: 'Entry', row: 0, path: 'chr:/c0001', value: '4294967297', source: 'e42', blank: false }],
  },
  Tokens: {
    ...base,
    maps: [{ ...mission, block: null }],
    rows: [{ kind: 'Tokens', row: 0, id: 1, name: 'arms', enemy, expected: 7, param_loaded: true }],
  },
  Threads: { ...base, maps: [mission], rows: [{ kind: 'Threads', row: 0, map, index: 0, slots: [0, 1, 2], enemy }] },
}
let project = 2700
const button = (name: string) => screen.getByRole('button', { name, exact: true })
const field = (name: string) => screen.getByRole('textbox', { name, exact: true })
async function type(name: string, value: string) {
  await field(name).fill(value)
  await userEvent.keyboard('{Enter}')
}

async function setup(kind: ListKind, more: MockHandlers = {}, total = 1) {
  await screen.viewport(1000, 1200)
  const path = '/map/0010'
  const mock = mockBackend({
    'map/lists/files': () => [
      {
        path,
        name: '0010',
        map: null,
        ...target,
        dirty: true,
        mission_name: kind === 'Threads' ? 'First mission' : null,
      },
    ],
    'map/lists/open': () => 4,
    'platform/write-clipboard': () => null,
    'map/lists/revert': () => null,
    'map/lists/create': () => 8,
    'map/activate-view': () => null,
    'map/select': () => null,
    'map/selection/view': () => null,
    'map/lists/show': ({ map }) => ({ ...states[kind], requested_map: map }),
    'map/lists/blocks': () => ({ m02_00_00_00: 16 }),
    'map/lists/edit': () => null,
    'map/lists/import': () => 'e99',
    'map/lists/revert-kind': () => null,
    'map/lists/save-kind': () => ({ saved: [], failed: [], warnings: [] }),
    ...more,
  })
  const id = project++
  render(Panel, { of: { Entry, Load, Threads, Tokens }[kind], project: id })
  const sent = (name: string) => mock.calls.filter((c) => c.name === name).map((c) => c.args)
  await screen.getByRole('combobox', { name: /^File:/ }).click()
  const option = screen.getByRole('option', { name: kind === 'Threads' ? /First mission/ : /0010/ })
  expect(sent('map/lists/open')).toEqual([])
  await option.click()
  await expect.element(screen.getByText('Entries (' + total + ')')).toBeVisible()
  expect(sent('map/lists/open')).toEqual([{ kind, path }])
  return Object.assign(sent, { project: id })
}

test('edit a load list by row or raw text, hide blank lines and save the displayed revisions', async () => {
  const sent = await setup('Load')
  await type('MAP_FileTool_Path', 'map:/c')
  await expect
    .poll(() => sent('map/lists/edit'))
    .toContainEqual({ target, view: 0, change: { Line: { row: 0, path: 'map:/c', comment: '' } } })
  await screen.getByRole('checkbox', { name: 'MAP_FileTool_Enabled' }).click()
  await expect
    .poll(() => sent('map/lists/edit').at(-1))
    .toMatchObject({ change: { Enable: { row: 0, enabled: false } } })
  await screen.getByRole('checkbox', { name: 'MAPLST_Hide_Blank' }).click()
  await expect.poll(() => sent('map/lists/show').at(-1)).toMatchObject({ hide_blank: true })
  await button('MAP_FileTool_Raw').click()
  const raw = field('MAP_FileTool_Raw')
  await expect.element(raw).toHaveValue('map:/a\n')
  await raw.fill('other:/b')
  await expect.element(button('Save all (1)')).toBeDisabled()
  await button('MAP_FileTool_Apply').click()
  await expect
    .poll(() => sent('map/lists/edit').at(-1))
    .toMatchObject({ target, change: { Raw: { value: 'other:/b' } } })
  await button('Save all (1)').click()
  await expect.poll(() => sent('map/lists/save-kind')).toEqual([{ kind: 'Load', revisions: [target] }])
})

test('entry files open on selection, show the original 64-bit value and source, and ask before grouped revert', async () => {
  const sent = await setup('Entry')
  await expect.element(screen.getByText('4294967297')).toBeVisible()
  await expect.element(screen.getByText('00000001')).toBeVisible()
  await expect.element(screen.getByText('Copied from e42')).toBeVisible()
  await type('MAP_FileTool_Path', 'chr:/c2')
  await button('MAP_FileTool_Add').click()
  await expect.poll(() => sent('map/lists/import')).toEqual([{ view: 0, target, path: 'chr:/c2', blank: false }])
  await button('Revert all (1)').click()
  expect(sent('map/lists/revert-kind')).toEqual([])
  await screen.getByRole('dialog').getByRole('button', { name: 'Revert all (1)' }).click()
  await expect.poll(() => sent('map/lists/revert-kind')).toEqual([{ kind: 'Entry', revisions: [target] }])
})

test('a path without a known hash stays in the field', async () => {
  const sent = await setup('Entry', {
    'map/lists/import': () => {
      throw new ApiError({ code: 'Refused', message: 'Nobody has it', details: null })
    },
  })
  await type('MAP_FileTool_Path', 'chr:/c2')
  await button('MAP_FileTool_Add').click()
  await expect.poll(() => sent('map/lists/import').length).toBe(1)
  await expect.element(field('MAP_FileTool_Path')).toHaveValue('chr:/c2')
})

test('compare tokens with the loaded map and update a single row', async () => {
  const sent = await setup('Tokens')
  await expect.element(screen.getByText('arms')).toBeVisible()
  await expect.element(screen.getByText('MAP_FileTool_Expected')).toBeVisible()
  await type('MAP_FileTool_Token', '9')
  await expect
    .poll(() => sent('map/lists/edit'))
    .toEqual([{ view: 0, target, change: { Token: { map, row: 0, id: 9 } } }])
})

test('mission names, known blocks, missing rows and slot validation', async () => {
  const sent = await setup('Threads')
  await expect.element(screen.getByText('3 enemies, 2 missing, 0 extra')).toBeVisible()
  await type('MAP_FileTool_Map', 'm02_00_00_00')
  await expect.element(screen.getByText('Block 16')).toBeVisible()
  await expect.element(screen.getByText('0x10')).toBeVisible()
  await expect.element(screen.getByText('0x08')).toBeVisible()
  await button('MAP_FileTool_AddMap').click()
  await expect
    .poll(() => sent('map/lists/edit'))
    .toContainEqual({ view: 0, target, change: { AddMap: { map: 'm02_00_00_00', block: 16 } } })
  await type('Slot 12', '12')
  await expect.element(field('Slot 12')).toHaveAttribute('aria-invalid', 'true')
  await type('Slot 12', '11')
  await expect
    .poll(() => sent('map/lists/edit').at(-1))
    .toMatchObject({ target, change: { Thread: { row: 0, index: 0, slots: [0, 1, 11] } } })
})

test('rows can only be generated with every listed map loaded', async () => {
  await setup('Threads', { 'map/lists/show': () => ({ ...states.Threads, maps: [{ ...mission, loaded: null }] }) })
  await expect.element(button('MAP_FileTool_Generate')).toBeDisabled()
  await expect.element(screen.getByText('Load ' + map + ' to generate rows')).toBeVisible()
})

test('comment lines, disabled paths and row insertion keep the displayed revision', async () => {
  const sent = await setup(
    'Load',
    {
      'map/lists/show': () => ({
        ...states.Load,
        rows: [
          { kind: 'Load', row: 0, path: '', comment: '# Maps', enabled: null },
          { kind: 'Load', row: 1, path: '', comment: '#map:/b', enabled: false },
          { kind: 'Load', row: 2, path: 'map:/a', comment: '', enabled: true },
        ],
        total: 3,
      }),
    },
    3,
  )
  const paths = field('MAP_FileTool_Path')
  await expect.element(paths.first()).toBeDisabled()
  await expect.element(paths.last()).toHaveValue('map:/a')
  expect(paths.elements()).toHaveLength(2)
  await screen.getByRole('checkbox', { name: 'MAP_FileTool_Enabled' }).first().click()
  await button('MAP_FileTool_Comment').click()
  await button('MAPLST_Add_Blank_Line').click()
  await screen.getByText('#2', { exact: true }).click({ button: 'right' })
  await screen.getByRole('menuitem', { name: 'MAPLST_Insert_Below' }).click()
  await expect
    .poll(() => sent('map/lists/edit'))
    .toEqual([
      { view: 0, target, change: { Enable: { row: 1, enabled: true } } },
      { view: 0, target, change: { AddLine: { at: null, value: '#' } } },
      { view: 0, target, change: { AddLine: { at: null, value: '' } } },
      { view: 0, target, change: { AddLine: { at: 3, value: 'map:/MapStudio/' } } },
    ])
  await button('MAP_FileTool_Revert').click()
  expect(sent('map/lists/revert')).toEqual([])
  await screen.getByRole('dialog').getByRole('button', { name: 'MAP_FileTool_Revert' }).click()
  await expect.poll(() => sent('map/lists/revert')).toEqual([target])
})

test('an entry selects and frames its owner, deletes one row and copies from the selected revision', async () => {
  const sent = await setup('Entry')
  await button(enemy.name).click()
  await expect.poll(() => sharedOf(sent.project).wanted[0]).toEqual({ object: enemy.id })
  expect(sent('map/activate-view')).toEqual([{ view: 0 }])
  await expect
    .poll(() => sent('map/selection/view'))
    .toEqual([{ view: 0, map: enemy.doc, objects: [enemy.id], command: 'Frame' }])
  await screen.getByText('chr:/c0001').click({ button: 'right' })
  await screen.getByRole('menuitem', { name: 'MAPLST_Copy_Path' }).click()
  await expect.poll(() => sent('platform/write-clipboard')).toEqual(['chr:/c0001'])
  await screen.getByText('chr:/c0001').click({ button: 'right' })
  await screen.getByRole('menuitem', { name: 'MAPLST_Delete' }).click()
  await expect
    .poll(() => sent('map/lists/edit'))
    .toEqual([{ view: 0, target, change: { Remove: { row: 0, map: null } } }])
  await type('MAP_FileTool_ListName', 'e2')
  await button('MAP_FileTool_Copy').click()
  await expect.poll(() => sent('map/lists/create')).toEqual([{ Entry: { source: target, name: 'e2' } }])
})

test('missing token rows and enemies are distinct and regeneration uses the selected map', async () => {
  const sent = await setup(
    'Tokens',
    {
      'map/lists/show': () => ({
        ...states.Tokens,
        maps: [{ ...mission, block: null, loaded: 1, count: 2, missing: 0, past: 1 }],
        rows: [
          ...states.Tokens.rows,
          { kind: 'Tokens', row: 1, id: 9, name: null, enemy: null, expected: null, param_loaded: true },
        ],
        total: 2,
      }),
    },
    2,
  )
  await expect.element(screen.getByText('MAP_FileTool_NoRow')).toBeVisible()
  await expect.element(screen.getByText('MAPLST_No_Enemy')).toBeVisible()
  await button(enemy.name).click()
  await expect.poll(() => sent('map/select')).toEqual([{ view: 0, objects: [enemy.id], mode: 'Replace' }])
  const first = field('MAP_FileTool_Token').first()
  await first.fill('1.5')
  await userEvent.keyboard('{Enter}')
  await expect.element(first).toHaveAttribute('aria-invalid', 'true')
  await first.fill('-7')
  await userEvent.keyboard('{Enter}')
  await button('MAP_FileTool_Generate').click()
  await screen.getByRole('dialog').getByRole('button', { name: 'MAP_FileTool_Generate' }).click()
  await type('MAP_FileTool_Map', 'm02_00_00_00')
  await button('MAP_FileTool_AddMap').click()
  await expect
    .poll(() => sent('map/lists/edit'))
    .toEqual([
      { view: 0, target, change: { Token: { row: 0, map, id: -7 } } },
      { view: 0, target, change: { Generate: { map } } },
      { view: 0, target, change: { AddMap: { map: 'm02_00_00_00', block: 0 } } },
    ])
})

test('mission generation, slot and index changes, manual block and removal match their row', async () => {
  let page = states.Threads
  const sent = await setup('Threads', {
    'map/lists/show': ({ map }) => ({ ...page, requested_map: map }),
    'map/lists/edit': ({ change }) => {
      if (typeof change === 'object' && 'Thread' in change) {
        const item = change.Thread
        page = {
          ...page,
          version: page.version + 1,
          rows: page.rows.map((row) => (row.kind === 'Threads' && row.row === item.row ? { ...row, ...item } : row)),
        }
      }
      return null
    },
  })
  await button('MAP_FileTool_Generate').click()
  await screen.getByRole('dialog').getByRole('button', { name: 'MAP_FileTool_Generate' }).click()
  await type('Slot 6', '6')
  await expect.element(field('Slot 6')).toHaveAttribute('aria-invalid', 'true')
  await type('Slot 6', '4')
  await expect.poll(() => page.version).toBe(10)
  await type('MAP_FileTool_Index', '9')
  await expect.poll(() => page.version).toBe(11)
  await type('MAP_FileTool_Map', 'm03_00_00_00')
  await type('MAP_FileTool_Block', '20')
  await button('MAP_FileTool_AddMap').click()
  await expect.element(field('MAP_FileTool_Map')).toHaveValue('')
  await button('MAP_FileTool_RemoveMap').click()
  await screen.getByRole('dialog').getByRole('button', { name: 'MAP_FileTool_RemoveMap' }).click()
  await expect
    .poll(() => sent('map/lists/edit'))
    .toEqual([
      { view: 0, target, change: { Generate: { map: null } } },
      { view: 0, target, change: { Thread: { row: 0, index: 0, slots: [0, 4, 2] } } },
      { view: 0, target: { ...target, version: 10 }, change: { Thread: { row: 0, index: 9, slots: [0, 4, 2] } } },
      { view: 0, target: { ...target, version: 11 }, change: { AddMap: { map: 'm03_00_00_00', block: 20 } } },
      { view: 0, target: { ...target, version: 11 }, change: { RemoveMap: { map } } },
    ])
})

test('a signed full hash keeps all eight digits of its unsigned path hash', async () => {
  await setup('Entry', {
    'map/lists/show': () => ({
      ...states.Entry,
      rows: [{ kind: 'Entry', row: 0, path: 'chr:/p', value: '-1', blank: false, source: null }],
    }),
  })
  await expect.element(screen.getByText('FFFFFFFF')).toBeVisible()
  await expect.element(screen.getByText('-1')).toBeVisible()
})
