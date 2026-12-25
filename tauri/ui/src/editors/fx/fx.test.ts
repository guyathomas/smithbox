import type { Component } from 'svelte'
import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { FxRow, FxViewInfo } from '../../bindings/ed-fx/ui_list'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import Panel from './Panel.test.svelte'
import './tools/panels'
import References from './tools/References.svelte'
import Resources from './tools/Resources.svelte'
import Search from './tools/Search.svelte'
import EffectList from './ui/EffectList.svelte'
import './ui/panels'

setTexts({
  FX_EffectList_Binder_Count: '{0} binders',
  FX_EffectList_Binders_Some: '{0} of {1}',
  FX_EffectList_Change_Id_Proxies: 'Update {0} effects',
  FX_EffectList_Compare_Count: '{0} differences',
  FX_EffectList_Compare_Title: 'Compare {0} and {1}',
  FX_EffectList_Delete_Params: 'In {0} params: {1}',
  FX_EffectList_Delete_Started_By: 'Started by {0}: {1}',
  FX_EffectList_Export: 'Export {0}',
  FX_EffectList_Import: 'Import {0}',
  FX_EffectList_Missing_Effect: '{0} (missing)',
  FX_EffectList_Project_Check_Summary: '{0} checked, {1} problems in {2}',
  FX_EffectList_Targets: '{0} picked',
  FX_ReferencesTool_External_Status: 'Scanned {0}: {1} in {2}',
  FX_ResourcesTool_Summary: '{0} used, {1} missing, {2} elsewhere',
  FX_SearchTool_Count: '{0} found',
})

const effect = (id: number, more: Partial<FxRow> = {}): FxRow => ({
  doc: id + 1000,
  id,
  name: `f${String(id).padStart(9, '0')}`,
  alias: '',
  hasVersions: false,
  isOpen: true,
  isFavorite: false,
  canRevert: false,
  canCompare: false,
  ...more,
})
const flame = effect(300, { alias: 'Flame', isFavorite: true, canRevert: true, canCompare: true })
const smoke = effect(301)
const all = [flame, smoke, effect(302, { isOpen: false })]
const [COMMON, MAP] = ['/sfx/common.ffxbnd.dcx', '/sfx/m10.ffxbnd.dcx']

const view: FxViewInfo = {
  isIndexed: true,
  error: null,
  count: 3,
  extension: '.fxr',
  isOlder: false,
  isScanned: true,
  shown: { doc: 1300, id: 300, name: flame.name, alias: 'Flame', revision: 1, error: null, versions: [] },
  picked: [flame],
  item: null,
  jumps: 0,
  row: 1300,
  heading: null,
}
const nothing = () => null
const edited = () => ({ docs: [1300], ids: 'All' as const, reveal: null, version: 2 })

let project = 900
async function setup(of: Component<Record<string, never>>, more: MockHandlers = {}, info: Partial<FxViewInfo> = {}) {
  await screen.viewport(1100, 750)
  const now = { ...view, ...info }
  const cells = (row: FxRow) => [
    row.name,
    row.alias,
    row.id === 301 ? '1' : '',
    row.isFavorite ? '1' : '',
    row.id === 300 ? '2' : '',
    COMMON,
    JSON.stringify(row),
  ]
  const lists = fakeLists({ 'fx/effects': all.map((row) => ({ id: row.doc, cells: cells(row) })) })
  // Its own filter is a text
  const unfiltered = (args: unknown) => ({ ...(args as object), filter: '' })
  const mock = mockBackend({
    ...lists.handlers,
    'list/open': (args, ...rest) => lists.handlers['list/open']!({ ...args, args: unfiltered(args.args) }, ...rest),
    'list/refresh': (args, ...rest) =>
      lists.handlers['list/refresh']!({ ...args, args: unfiltered(args.args) }, ...rest),
    'fx/view/info': () => ({ ...now }),
    'fx/list/filters': () => ['All', 'Modified', 'UsesResource', 'Problems'],
    'fx/list/shows': () => true,
    'fx/binders': () => [
      { path: COMMON, name: 'common' },
      { path: MAP, name: 'm10' },
    ],
    'fx/effects/in-binders': () => [{ path: COMMON, count: 1 }],
    'fx/effects/free-id': ({ id }) => id + 2,
    'fx/effects/id': ({ id }) => {
      const found = all.find((row) => row.id === id)
      return { name: effect(id).name, doc: found?.doc ?? null, alias: found?.alias ?? '', isTaken: !!found }
    },
    'fx/lookups/used-by': () => ({
      isScanned: true,
      starts: [{ id: 5, doc: null, name: 'f000000005', alias: '' }],
      startedBy: [{ id: 301, doc: 1301, name: smoke.name, alias: 'Smoke' }],
      resources: [],
      params: [{ effect: 300, param: 'Bullet', row: 7, rowName: 'Arrow', field: 'sfxId', command: 'param/select/7' }],
    }),
    'fx/references/info': () => ({ scannedAt: '2026-01-02T03:04:05Z', sources: 3, uses: 9, isStale: true }),
    'fx/references/uses': () => [{ Id: 300, Kind: 'TAE', Source: 'c1000', Label: 'c1000 a00', Command: null }],
    'settings/get': () => ({ FxEditor_EffectList_Display_Aliases: true, FxEditor_EffectList_Group_By_Binder: true }),
    'platform/write-clipboard': nothing,
    'project/navigate': nothing,
    ...more,
  })
  const id = ++project
  const page = await render(Panel, { of, project: id })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const update = (change: Partial<FxViewInfo>) => {
    Object.assign(now, change)
    mock.emit({ kind: 'view-changed', project: id, editor: 'fx', view: 0, change: 'Active' })
  }
  return { page, mock, lists, sent, update }
}
const item = (name: string | RegExp) => screen.getByRole('menuitem', { name })
const button = (name: string | RegExp) => screen.getByRole('button', { name })
const row = (name: string | RegExp) => screen.getByRole('option', { name })
const menuOf = (name: RegExp) => row(name).click({ button: 'right' })
const lastArgs = (sent: unknown[]) => (sent.at(-1) as { args: unknown }).args

test('the effects are found once, and then listed', async () => {
  let isDone = false
  const { sent, update } = await setup(
    EffectList,
    {
      'fx/index': () => {
        isDone = true
        update({ isIndexed: true })
        return null
      },
    },
    { isIndexed: false },
  )
  await expect.element(row(/^f000000300/)).toBeVisible()
  expect(isDone).toBe(true)
  expect(sent('fx/index')).toHaveLength(1)
  await expect.element(row(/^f000000301\*/)).toBeVisible()
  await expect.element(screen.getByText('[2 binders]')).toBeVisible()
})

test('a search, a filter and a resource', async () => {
  const { sent } = await setup(EffectList, {
    'fx/check/run': () => ({ checked: 0, problems: [] }),
    'fx/check/result': nothing,
  })
  await expect.element(row(/^f000000300/)).toBeVisible()
  await screen.getByRole('textbox', { name: 'FX_List_Search' }).fill('30')
  await vi.waitFor(() => expect(lastArgs(sent('list/refresh'))).toMatchObject({ text: '30', openAll: true }))
  const filter = screen.getByRole('combobox', { name: /^FX_EffectList_Filter_TT/ })
  await filter.click()
  await row('FX_EffectList_Filter_UsesResource').click()
  await screen.getByRole('textbox', { name: 'FX_EffectList_Filter_UsesResource' }).fill('88')
  await userEvent.keyboard('{Tab}')
  await vi.waitFor(() =>
    expect(lastArgs(sent('list/refresh'))).toMatchObject({ filter: 'UsesResource', resource: '88' }),
  )
  // Without a check there is nothing to list
  await filter.click()
  await row('FX_EffectList_Filter_Problems').click()
  await vi.waitFor(() => expect(sent('fx/check/run')).toHaveLength(1))
})

test('a jump opens the binder and clears what hides the effect', async () => {
  const { sent, update } = await setup(EffectList, { 'fx/list/shows': () => false })
  await screen.getByRole('textbox', { name: 'FX_List_Search' }).fill('302')
  await vi.waitFor(() => expect(lastArgs(sent('list/refresh'))).toMatchObject({ text: '302' }))
  update({ jumps: 1, heading: 77 })
  await vi.waitFor(() =>
    expect(lastArgs(sent('list/refresh'))).toMatchObject({ text: '', filter: 'All', openAll: true, toggled: [] }),
  )
  update({ jumps: 2, heading: 78 })
  await vi.waitFor(() => expect(sent('fx/list/shows')).toHaveLength(2))
})

test('a copy gets a free number and its binders', async () => {
  const { sent } = await setup(EffectList, { 'fx/effects/duplicate': edited })
  await menuOf(/^f000000300/)
  await item(/^FX_EffectList_Duplicate/).click()
  const id = screen.getByRole('textbox', { name: 'FX_EffectList_New_Id' })
  await expect.element(id).toHaveValue('303')
  const apply = button('FX_EffectList_Duplicate_Confirm')
  await id.fill('301')
  await expect.element(screen.getByText('FX_EffectTree_Extract_Taken').first()).toBeVisible()
  await expect.element(apply).toHaveAttribute('aria-disabled', 'true')
  await id.fill('305')
  await expect.element(screen.getByText('f000000305')).toBeVisible()

  await expect.element(screen.getByRole('checkbox', { name: 'common' })).toBeChecked()
  await screen.getByRole('checkbox', { name: 'common' }).click()
  await expect.element(screen.getByText('FX_EffectList_Binders_None').first()).toBeVisible()
  await screen.getByRole('checkbox', { name: 'm10' }).click()
  await apply.click()
  await vi.waitFor(() =>
    expect(sent('fx/effects/duplicate')).toEqual([{ view: 0, doc: 1300, id: 305, binders: [MAP] }]),
  )
  await expect.element(screen.getByRole('dialog')).not.toBeInTheDocument()
})

test('what several effects share', async () => {
  const { sent } = await setup(
    EffectList,
    { 'fx/effects/set-binders': nothing, 'fx/effects/uses': () => [], 'fx/effects/delete': edited },
    { picked: [flame, smoke] },
  )
  await menuOf(/^f000000300/)
  await expect.element(screen.getByText('2 picked')).toBeVisible()
  await expect.element(item(/^FX_EffectList_Change_Id/)).toHaveAttribute('aria-disabled', 'true')
  await expect.element(item(/^FX_EffectList_Compare_Pair/)).toBeVisible()
  await item(/^FX_EffectList_Copy_Id/).click()
  await vi.waitFor(() => expect(sent('platform/write-clipboard')).toEqual(['300\n301']))

  await menuOf(/^f000000300/)
  await item(/^FX_EffectList_Binders/).click()
  // One of the two is in it, which stays so
  await expect.element(screen.getByRole('checkbox', { name: 'common (1 of 2)' })).toBePartiallyChecked()
  await screen.getByRole('checkbox', { name: 'm10' }).click()
  await button('FX_EffectList_Apply').click()
  await vi.waitFor(() =>
    expect(sent('fx/effects/set-binders')).toEqual([{ view: 0, docs: [1300, 1301], all: [MAP], kept: [COMMON] }]),
  )
})

test('what would miss an effect is shown before it goes', async () => {
  const params = [{ effect: 300, param: 'Bullet', row: 7, rowName: '', field: 'sfxId', command: 'x' }]
  const { sent } = await setup(EffectList, {
    'fx/effects/uses': () => [
      {
        doc: 1300,
        id: 300,
        name: flame.name,
        alias: 'Flame',
        binders: 2,
        startedBy: [smoke.name],
        params,
        others: null,
      },
    ],
    'fx/effects/delete': edited,
  })
  await menuOf(/^f000000300/)
  await item(/^FX_EffectList_Delete/).click()
  await expect.element(screen.getByText('Started by 1: f000000301')).toBeVisible()
  await expect.element(screen.getByText('In 1 params: Bullet 7')).toBeVisible()
  await button('FX_EffectList_Delete_Confirm').click()
  await vi.waitFor(() => expect(sent('fx/effects/delete')).toEqual([{ view: 0, docs: [1300] }]))
})

test('another number, once it is known who starts the effect', async () => {
  let isScanned = false
  const { sent, update } = await setup(
    EffectList,
    {
      'fx/lookups/scan': () => {
        isScanned = true
        update({ isScanned })
        return null
      },
      'fx/effects/uses': () => [
        {
          doc: 1300,
          id: 300,
          name: flame.name,
          alias: 'Flame',
          binders: 2,
          startedBy: isScanned ? [smoke.name] : null,
          params: null,
          others: null,
        },
      ],
      'fx/effects/change-id': edited,
    },
    { isScanned: false },
  )
  await menuOf(/^f000000300/)
  await item(/^FX_EffectList_Change_Id/).click()
  await expect.element(screen.getByRole('checkbox', { name: 'Update 1 effects' })).toBeChecked()
  await button('FX_EffectList_Change_Id_Confirm').click()
  await vi.waitFor(() =>
    expect(sent('fx/effects/change-id')).toEqual([{ view: 0, doc: 1300, id: 303, updatesCallers: true }]),
  )
  expect(sent('fx/lookups/scan')).toHaveLength(1)
})

test('what uses an effect is in its menu', async () => {
  const { sent } = await setup(EffectList, { 'fx/view/go': nothing })
  await menuOf(/^f000000300/)
  await item(/^FX_EffectList_Starts/).click()
  await expect.element(item('f000000005 (missing)')).toHaveAttribute('aria-disabled', 'true')
  await item(/^FX_EffectList_Used_By/).click()
  await expect.element(item('[TAE] c1000 a00')).toHaveAttribute('aria-disabled', 'true')
  await item('f000000301 Smoke').click()
  await vi.waitFor(() => expect(sent('fx/view/go')).toEqual([{ view: 0, id: 301, place: null }]))

  await menuOf(/^f000000300/)
  await item(/^FX_EffectList_Used_By/).click()
  await item('Bullet 7 Arrow : sfxId').click()
  await vi.waitFor(() => expect(sent('project/navigate')).toEqual(['param/select/7']))
})

test('an effect is compared with the game and with others', async () => {
  const { sent } = await setup(EffectList, {
    'fx/compare': () => [
      { key: 'Root/0/Action 603', a: '1', b: null },
      { key: 'Root/1/Action 10', a: '2', b: '3' },
    ],
  })
  await menuOf(/^f000000300/)
  await item(/^FX_EffectList_Compare_Vanilla/).click()
  await expect.element(screen.getByText('2 differences')).toBeVisible()
  await expect.element(screen.getByText('FX_EffectList_Compare_Absent')).toBeVisible()
  await screen.getByRole('textbox', { name: 'FX_EffectList_Compare_Filter' }).fill('action 10')
  await expect.element(screen.getByText('Root/0/Action 603')).not.toBeInTheDocument()
  await button('FX_EffectList_Close').click()

  await menuOf(/^f000000300/)
  await item(/^FX_EffectList_Compare_With/).click()
  await screen.getByRole('dialog').getByRole('textbox').fill('301')
  await expect.element(screen.getByRole('dialog').getByText('f000000301')).toBeVisible()
  await button('FX_EffectList_Compare').click()
  await expect.element(screen.getByText('Compare f000000300 and f000000301')).toBeVisible()
  expect(sent('fx/compare')).toEqual([
    { a: { doc: 1300, isVanilla: false }, b: { doc: 1300, isVanilla: true } },
    { a: { doc: 1300, isVanilla: false }, b: { doc: 1301, isVanilla: false } },
  ])
})

test('an effect comes from a file', async () => {
  const { sent } = await setup(EffectList, {
    'platform/pick-file': () => '/tmp/f000000300.fxr',
    'fx/import/read': () => ({
      name: 'f000000300.fxr',
      id: 300,
      exists: true,
      warning: 'Another game',
      isRefused: false,
      binders: [COMMON],
    }),
    'fx/import/run': edited,
  })
  await button('Import .fxr').click()
  await expect.element(screen.getByText('Another game')).toBeVisible()
  await screen.getByRole('checkbox', { name: 'FX_EffectList_Import_Replace' }).click()
  const apply = button('FX_EffectList_Import_Confirm')
  await expect.element(apply).toHaveAttribute('aria-disabled', 'true')
  await screen.getByRole('textbox', { name: 'FX_EffectList_New_Id' }).fill('400')
  await expect.element(apply).not.toHaveAttribute('aria-disabled', 'true')
  await apply.click()
  await vi.waitFor(() =>
    expect(sent('fx/import/run')).toEqual([
      { view: 0, path: '/tmp/f000000300.fxr', id: 400, replaces: false, binders: [COMMON] },
    ]),
  )
})

test('the alias, a favorite, the game again and a file', async () => {
  const { sent } = await setup(EffectList, {
    'fx/effects/set-alias': () => ({ saved: [], failed: [], warnings: [] }),
    'fx/favorites/set': nothing,
    'fx/effects/revert': nothing,
    'fx/effects/export': () => 1,
    'platform/pick-save-path': () => '/tmp/mine.fxr',
  })
  await menuOf(/^f000000300/)
  await item(/^FX_EffectList_Edit_Alias/).click()
  await screen.getByRole('textbox', { name: 'FX_EffectList_Edit_Alias' }).fill(' Fire ')
  await button('FX_EffectList_Alias_Save').click()
  await vi.waitFor(() => expect(sent('fx/effects/set-alias')).toEqual([{ doc: 1300, name: 'Fire' }]))
  await menuOf(/^f000000300/)
  await item(/^FX_EffectList_Unfavorite/).click()
  await vi.waitFor(() => expect(sent('fx/favorites/set')).toEqual([{ ids: [300], isFavorite: false }]))
  await menuOf(/^f000000300/)
  await item(/^FX_EffectList_Revert/).click()
  await vi.waitFor(() => expect(sent('fx/effects/revert')).toEqual([{ view: 0, docs: [1300] }]))
  await menuOf(/^f000000300/)
  await item('Export .fxr').click()
  await vi.waitFor(() =>
    expect(sent('fx/effects/export')).toEqual([{ view: 0, docs: [1300], path: '/tmp/mine.fxr', isFolder: false }]),
  )
})

test('the project check leads to a node', async () => {
  let result: unknown = null
  const { sent } = await setup(EffectList, {
    'fx/check/run': () =>
      (result = { checked: 4, problems: [{ doc: 1301, effect: 301, place: '0/2', text: 'No action' }] }),
    'fx/check/result': () => result as never,
    'fx/effects/names': () => [{ name: smoke.name, alias: 'Smoke', doc: 1301, isTaken: true }],
    'fx/view/go': nothing,
  })
  await button('FX_EffectList_Project_Check').click()
  await expect.element(screen.getByText('4 checked, 1 problems in 1')).toBeVisible()
  await button('f000000301 Smoke').click()
  const place = { kind: 'node', path: '0/2', config: null, action: null }
  await vi.waitFor(() => expect(sent('fx/view/go')).toEqual([{ view: 0, id: 301, place }]))
  await expect.element(screen.getByRole('dialog')).not.toBeInTheDocument()
})

test('the references of the selected effect', async () => {
  const { sent } = await setup(References, {
    'fx/view/go': nothing,
    'fx/references/scan': () => ({ scannedAt: '', sources: 0, uses: 0, isStale: false }),
  })
  await button('f000000301 Smoke').click()
  await vi.waitFor(() => expect(sent('fx/view/go')).toEqual([{ view: 0, id: 301, place: null }]))
  await expect.element(button('f000000005 (missing)')).toHaveAttribute('aria-disabled', 'true')
  await button('Bullet 7 Arrow : sfxId').click()
  await vi.waitFor(() => expect(sent('project/navigate')).toEqual(['param/select/7']))
  await expect.element(screen.getByText('FX_ReferencesTool_External_Stale')).toBeVisible()
  await button('FX_ReferencesTool_Rescan').click()
  await vi.waitFor(() => expect(sent('fx/references/scan')).toHaveLength(1))
})

test('the resources of the selected effect', async () => {
  const resource = { kind: 'texture', id: 88, name: 's00088_a', binders: [COMMON], actions: ['Billboard'], action: 42 }
  const { sent } = await setup(Resources, {
    'fx/resources': () => [
      { ...resource, file: null, isNear: false },
      { ...resource, id: 89, name: 's00089_a', file: 's00089', isNear: false },
    ],
    'fx/resources/pending': () => [{ kind: 'model', file: 's1.flver', replaces: false, binders: ['common'] }],
    'fx/resources/remove-pending': nothing,
    'fx/view/select-item': nothing,
  })
  await expect.element(screen.getByText('2 used, 1 missing, 1 elsewhere')).toBeVisible()
  await button('FX_ResourcesTool_Select_Action').first().click()
  await vi.waitFor(() => expect(sent('fx/view/select-item')).toEqual([{ view: 0, item: 42 }]))
  await button('FX_ResourcesTool_Pending_Remove').click()
  await vi.waitFor(() => expect(sent('fx/resources/remove-pending')).toEqual([{ kind: 'model', file: 's1.flver' }]))
})

test('a search for actions', async () => {
  const place = { kind: 'node' as const, path: '0', config: 1, action: 2 }
  const { sent } = await setup(Search, {
    'fx/search': () => ({ found: [{ effect: 301, place, label: 'f000000301  node 0  Billboard' }], isCut: false }),
    'fx/view/go': nothing,
  })
  const start = button('FX_SearchTool_Search')
  await expect.element(start).toHaveAttribute('aria-disabled', 'true')
  await screen.getByRole('textbox', { name: 'FX_SearchTool_Value_Header' }).fill('size')
  await screen.getByRole('checkbox', { name: 'FX_SearchTool_Range' }).click()
  await screen.getByRole('textbox', { name: 'FX_List_Highest' }).fill('2.5')
  await userEvent.keyboard('{Enter}')
  const query = { action: '', value: 'size', range: [0, 2.5], resource: 0, onlyChanged: false }
  await vi.waitFor(() => expect(sent('fx/search')).toEqual([query]))
  await expect.element(screen.getByText('1 found')).toBeVisible()
  await button(/Billboard/).click()
  await vi.waitFor(() => expect(sent('fx/view/go')).toEqual([{ view: 0, id: 301, place }]))
})
