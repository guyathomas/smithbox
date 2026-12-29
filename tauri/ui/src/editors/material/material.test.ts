import type { Component } from 'svelte'
import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { MaterialInfo, MaterialShader } from '../../bindings/ed-material/analysis'
import type { MaterialViewState } from '../../bindings/ed-material/edit'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import { fakeProps, type FakeRow } from '$lib/props/testing'
import { menus } from '$lib/shell/define'
import { openTools } from '$lib/shell/state.svelte'
import './merge/panels'
import Panel from './Panel.test.svelte'
import Check from './tools/Check.svelte'
import './tools/panels'
import Search from './tools/Search.svelte'
import Shader from './tools/Shader.svelte'
import UsedBy from './tools/UsedBy.svelte'
import ContainerList from './ui/ContainerList.svelte'
import FileList from './ui/FileList.svelte'
import './ui/panels'
import Parameters from './ui/Parameters.svelte'
import Textures from './ui/Textures.svelte'

setTexts({
  MAT_CheckTool_Results_Summary: '{0} checked, {1} errors, {2} warnings',
  MAT_Cog_Kinds_Active: 'Kinds ({0})',
  MAT_FileList_Delete_Confirm: 'Remove {0} from {1}?',
  MAT_FileList_Name_Result: 'File: {0}',
  MAT_FileList_Used_By_Warning: '{0} models use it',
  MAT_List_Options: '{0}: options',
  MAT_List_Search: '{0}: search',
  MAT_SearchTool_Applied: 'Changed {0}, left {1}',
  MAT_SearchTool_Edit_Paths_Header: 'Edit {0} paths',
  MAT_SearchTool_Edit_Values_Header: 'Edit {0} values',
  MAT_SearchTool_Results_Capped: 'The first {0}',
  MAT_SearchTool_Results_Summary: '{0} results in {1} materials',
  MAT_Shader_Header: 'Shader: {0}',
  MAT_Shader_Known_Deformer: 'Moved by {0}',
  MAT_Shader_Missing: '{0} params and {1} samplers',
  MAT_Transfer_Export_Modified_Binder: 'Export modified in {0}',
  MAT_UsedBy_Scanned_At: 'Scanned {0}: {1}',
  MAT_UsedByTool_Count: '{0}: {1} models',
  MAT_Vanilla_Removed: '{0} are gone',
})

const none = { text: '', exact: false }
const panel: MaterialViewState = {
  view: 0,
  source: 'MATBIN',
  sources: ['MTD', 'MATBIN'],
  binder: 12,
  binderName: 'allmaterial',
  file: 14,
  key: 'N:\\matbin\\Rock.matbin',
  shortName: 'Rock',
  parameterSearch: none,
  textureSearch: none,
  containerSearch: none,
  fileSearch: none,
  kinds: [],
  allKinds: ['Metallic', 'Snow'],
  version: 1,
  docs: [12],
}
const info: MaterialInfo = {
  key: 'N:\\matbin\\Rock.matbin',
  shortName: 'Rock',
  source: 'MATBIN',
  isUnsaved: false,
  vanilla: 'Modified',
  kinds: ['Metallic'],
  shader: 'M[AMSN]',
  usedBy: 3,
  removed: ['g_Gone'],
  missingParams: ['g_BlendMode'],
  missingTextures: [],
  problems: [{ severity: 'error', text: 'Param g_Bad has type None', target: 'g_Bad' }],
  version: 1,
  docs: [12],
}

let project = 700
async function setup(of: Component<Record<string, never>>, more: MockHandlers = {}) {
  await screen.viewport(1100, 750)
  const lists = fakeLists({
    'material/containers': [
      { id: 12, cells: ['allmaterial', '/material/allmaterial.matbinbnd.dcx', '1'] },
      { id: 23, cells: ['allmaterial_dlc01', '/material/allmaterial_dlc01.matbinbnd.dcx', ''] },
    ],
    'material/files': [
      { id: 13, cells: ['c1000_Body', '', ''] },
      { id: 14, cells: ['Rock', '1', ''], vanilla: 'Modified' },
      { id: 15, cells: ['readme', '', '1'] },
    ],
    'material/texture-names': [
      { id: 0, cells: ['mine_a', '/parts/bd_m_1000.partsbnd.dcx'] },
      { id: 1, cells: ['rock_a', '/chr/c1000.texbnd.dcx'] },
    ],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'material/view/state': () => panel,
    'material/file': () => info,
    'material/textures': () => ({ scannedAt: null, isStale: false, names: 0 }),
    'material/view/search': nothing,
    'material/view/select-file': nothing,
    'settings/get': () => ({}),
    'platform/write-clipboard': nothing,
    'platform/read-clipboard': () => '{"copied":1}',
    ...more,
  })
  const id = ++project
  const page = await render(Panel, { of, project: id })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const changed = () => mock.emit({ kind: 'view-changed', project: id, editor: 'material', view: 0, change: 'Filter' })
  return { page, mock, sent, changed }
}
const nothing = () => null
const item = (name: string | RegExp) => screen.getByRole('menuitem', { name })
const button = (name: string | RegExp) => screen.getByRole('button', { name })

test('the binders of both kinds', async () => {
  const { page, sent } = await setup(ContainerList, {
    'material/view/select-source': nothing,
    'material/view/search-list': nothing,
    'material/modified-count': () => 2,
    'platform/pick-save-path': () => '/tmp/out.json',
    'material/export-modified': () => ({ path: '/tmp/out.json', materials: 2 }),
  })
  await expect.element(page.getByRole('option', { name: /^allmaterial\*/ })).toBeVisible()
  await page.getByRole('option', { name: /dlc01/ }).click({ button: 'right' })
  await item('Export modified in allmaterial...').click()
  await vi.waitFor(() => expect(sent('material/export-modified')).toEqual([{ binder: 12, path: '/tmp/out.json' }]))
  await page.getByRole('textbox', { name: /: search/ }).fill('dlc')
  await vi.waitFor(() =>
    expect(sent('material/view/search-list')).toEqual([{ view: 0, list: 'Containers', text: 'dlc', exact: false }]),
  )
  await page.getByRole('tab', { name: 'MAT_ContainerList_Tab_MTD' }).click()
  expect(sent('material/view/select-source')).toEqual([{ view: 0, source: 'MTD' }])
})

test('nothing is written when no material was changed', async () => {
  const { page, sent } = await setup(ContainerList, { 'material/modified-count': () => 0 })
  await page.getByRole('option', { name: /dlc01/ }).click({ button: 'right' })
  await item('MAT_Transfer_Export_Modified...').click()
  await vi.waitFor(() => expect(sent('material/modified-count')).toEqual([{ binder: null }]))
  expect(sent('platform/pick-save-path')).toEqual([])
})

test('View shows and changes the live preview setting', async () => {
  const { sent } = await setup(FileList, {
    'settings/get': () => ({ MaterialEditor_Live_Preview: true }),
    'settings/set': nothing,
  })
  const editor = 'material'
  const item = () =>
    [...menus.values()]
      .find((menu) => menu.editor === editor)
      ?.view?.({ api: undefined, editor, view: 0, history: { editor, view: 0 } })[0]
  await vi.waitFor(() => expect(item()).toMatchObject({ label: 'MAT_View_Toggle_Live_Preview', checked: true }))
  const toggle = item()
  if (toggle && toggle !== '-' && 'onselect' in toggle) toggle.onselect?.()
  await vi.waitFor(() => expect(sent('settings/set')).toEqual([{ values: { MaterialEditor_Live_Preview: false } }]))
})

test('Data Transfer opens Merge even before selecting a material', async () => {
  await setup(FileList, { 'material/view/state': () => ({ ...panel, file: null }) })
  const editor = 'material'
  const transfer = [...menus.values()]
    .find((menu) => menu.editor === editor)
    ?.more?.find((menu) => menu.label === 'MAT_Tools_Data_Transfer')
  const [merge] = transfer!.items({ api: undefined, editor, view: 0, history: { editor, view: 0 } })
  expect(merge).toMatchObject({ label: 'MAT_Merge_Menu', tip: 'MAT_Merge_Menu_TT' })
  if (merge && merge !== '-' && 'onselect' in merge) merge.onselect?.()
  expect(openTools.get(editor)).toBe('material/merge')
  openTools.delete(editor)
})

test('a copy of a material gets a name that is free', async () => {
  const { page, sent } = await setup(FileList, {
    'material/file/unique-name': () => 'Rock_1',
    'material/file/name-problem': ({ name }) =>
      name === 'readme' ? { problem: 'It is taken', result: null } : { problem: null, result: `N:\\${name}.matbin` },
    'material/file/duplicate': nothing,
  })
  await page.getByRole('option', { name: /Rock/ }).click({ button: 'right' })
  await item(/MAT_FileList_Action_Duplicate/).click()
  const box = screen.getByRole('dialog')
  const name = box.getByRole('textbox')
  const apply = box.getByRole('button', { name: 'MAT_FileList_Action_Duplicate' })
  await expect.element(name).toHaveValue('Rock_1')
  await expect.element(box.getByText('File: N:\\Rock_1.matbin')).toBeVisible()
  await name.fill('readme')
  await expect.element(box.getByText('It is taken')).toBeVisible()
  await expect.element(apply).toBeDisabled()
  await name.fill('Rock_new')
  await apply.click()
  await expect.element(box).not.toBeInTheDocument()
  expect(sent('material/file/duplicate')).toEqual([{ view: 0, file: 14, name: 'Rock_new' }])
})

test('before a material is deleted, it is said who uses it', async () => {
  const { page, sent } = await setup(FileList, { 'material/file/delete': nothing })
  await page.getByRole('button', { name: 'MAT_FileList_Action_Delete' }).click()
  const box = screen.getByRole('dialog')
  await expect.element(box.getByText(/Remove Rock from allmaterial\?[\s\S]*3 models use it/)).toBeVisible()
  await box.getByRole('button', { name: 'MAT_FileList_Action_Delete' }).click()
  await vi.waitFor(() => expect(sent('material/file/delete')).toEqual([{ view: 0, file: 14 }]))
})

test('a material goes to the clipboard and over another one', async () => {
  const { page, sent } = await setup(FileList, {
    'material/file/json': () => '{"Name":"Rock"}',
    'material/file/paste': nothing,
  })
  const row = page.getByRole('option', { name: /Rock/ })
  await row.click({ button: 'right' })
  await item(/MAT_Transfer_Copy/).click()
  await vi.waitFor(() => expect(sent('platform/write-clipboard')).toEqual(['{"Name":"Rock"}']))
  await row.click({ button: 'right' })
  await item(/MAT_Transfer_Paste/).click()
  await vi.waitFor(() => expect(sent('material/file/paste')).toEqual([{ view: 0, file: 14, text: '{"copied":1}' }]))
})

test('the kinds and the settings of the file list', async () => {
  let shown = panel
  const { page, sent, changed } = await setup(FileList, {
    'material/view/state': () => shown,
    'material/view/show-kinds': nothing,
    'settings/set': nothing,
  })
  await page.getByRole('button', { name: 'MAT_FileList_Header_File_List: options' }).click()
  await screen.getByRole('menuitemcheckbox', { name: 'MAT_Cog_Modified_Only' }).click()
  expect(sent('settings/set')).toEqual([{ values: { MaterialEditor_FileList_Modified_Only: true } }])
  await item('MAT_Cog_Kinds').hover()
  await screen.getByRole('menuitemcheckbox', { name: 'MAT_Kind_Snow' }).click()
  expect(sent('material/view/show-kinds')).toEqual([{ view: 0, kinds: ['Snow'] }])
  shown = { ...panel, kinds: ['Snow'], version: 2 }
  changed()
  await expect.element(item('Kinds (1)')).toBeVisible()
  await screen.getByRole('menuitemcheckbox', { name: 'MAT_Kind_Metallic' }).click()
  expect(sent('material/view/show-kinds')[1]).toEqual({ view: 0, kinds: ['Snow', 'Metallic'] })
})

const group = { kind: 'Group' } as const
const text = { kind: 'Text', multiline: false, maxLength: null } as unknown as FakeRow['widget']
const custom = (name: string, data: unknown) => ({ kind: 'Custom', name, data }) as const

test('the parameters, with what is about the whole material', async () => {
  const props = fakeProps({
    14: [
      { path: 'ShaderPath', widget: text, value: ['a.shader'] },
      { path: 'Params', widget: group, value: ['2'] },
      {
        path: 'Params[0]',
        widget: group,
        decorations: [
          custom('material-entry', { list: 'Params', index: 0, name: 'g_Bad', vanilla: 'Modified' }),
          custom('material-uses', { text: 'Blend mode (+1)', all: ['Blend mode', 'Two-sided'] }),
          custom('material-type', 'MATBIN.Param'),
        ],
      },
      { path: 'Params[0].Key', widget: text, value: ['1'], decorations: [custom('material-fix-key', null)] },
    ],
  })
  const { page, sent } = await setup(Parameters, {
    ...props.handlers,
    'platform/write-clipboard': nothing,
    'material/file/revert': nothing,
    'material/entries/restore': nothing,
    'material/entry/revert': nothing,
    'material/entry/fix-key': nothing,
    'material/entry/json': () => '{"Param":1}',
    'material/entry/paste': nothing,
  })
  await page.getByRole('button', { name: /g_Bad has type None/ }).click()
  expect(sent('material/view/search')).toEqual([{ view: 0, section: null, text: 'g_Bad', exact: false }])
  await page.getByRole('button', { name: 'MAT_Vanilla_Restore' }).click()
  expect(sent('material/entries/restore')).toEqual([{ view: 0, file: 14 }])
  await page.getByRole('button', { name: 'MAT_Vanilla_Revert_Material' }).last().click()
  expect(sent('material/file/revert')).toEqual([{ view: 0, file: 14 }])

  await expect.element(page.getByText('Blend mode (+1)')).toBeVisible()
  await page.getByRole('button', { name: 'MAT_Vanilla_Revert_Entry', exact: true }).click()
  expect(sent('material/entry/revert')).toEqual([{ view: 0, file: 14, list: 'Params', index: 0 }])
  await page.getByRole('button', { name: 'MAT_Properties_Fix_Key' }).click()
  expect(sent('material/entry/fix-key')).toEqual([{ view: 0, file: 14, path: 'Params[0].Key' }])

  const entry = page.getByText('Params[0]', { exact: true })
  await entry.click({ button: 'right' })
  await item('MAT_Entry_Copy').click()
  await vi.waitFor(() => expect(sent('platform/write-clipboard')).toEqual(['{"Param":1}']))
  await entry.click({ button: 'right' })
  await item('MAT_Entry_Paste_Over').click()
  await vi.waitFor(() =>
    expect(sent('material/entry/paste')).toEqual([
      { view: 0, file: 14, list: 'Params', index: 0, over: true, text: '{"copied":1}' },
    ]),
  )
})

const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=='
function picture(width: number, height: number): ArrayBuffer {
  const png = Uint8Array.from(atob(PNG), (letter) => letter.charCodeAt(0))
  const all = new Uint8Array(8 + png.length)
  const head = new DataView(all.buffer)
  head.setUint32(0, width, true)
  head.setUint32(4, height, true)
  all.set(png, 8)
  return all.buffer
}

test('the textures have pictures, and another one can be picked', async () => {
  const props = fakeProps({
    14: [
      {
        path: 'Samplers[1].Path',
        widget: text,
        value: ['N:\\rock_a.tif'],
        decorations: [custom('material-texture', 'rock_a')],
      },
      { path: 'Samplers[2].Path', widget: text, value: [''], decorations: [custom('material-texture', '')] },
      { path: 'Samplers[3].Path', widget: text, value: ['x'], decorations: [custom('material-texture', 'x')] },
    ],
  })
  const { page, sent } = await setup(Textures, {
    ...props.handlers,
    'settings/get': () => ({ MaterialEditor_Textures_Display_Preview: true }),
    'material/textures': () => ({ scannedAt: '2026-12-25T01:00:00Z', isStale: false, names: 2 }),
    'material/textures/find': ({ name }) => ({
      name,
      containers: name === 'rock_a' ? ['/chr/c1000.texbnd.dcx'] : [],
      link: name === 'rock_a' ? 'texture/view/rock_a' : null,
    }),
    'material/textures/preview': () => picture(512, 256),
    'material/entry/set-texture': nothing,
  })
  await expect.element(page.getByRole('img', { name: 'rock_a' })).toBeVisible()
  await expect.element(page.getByText('512 × 256')).toBeVisible()
  await expect.element(page.getByText('MAT_Texture_Preview_Empty')).toBeVisible()
  await expect.element(page.getByText('MAT_Texture_Preview_Not_Found')).toBeVisible()
  expect(sent('material/textures/preview')).toMatchObject([{ name: 'rock_a', reload: false }])

  const row = page.getByText('Samplers[1].Path', { exact: true })
  await row.click({ button: 'right' })
  await item('MAT_Texture_Reload_Preview').click()
  await vi.waitFor(() => expect(sent('material/textures/preview')[1]).toMatchObject({ name: 'rock_a', reload: true }))

  await row.click({ button: 'right' })
  await item('MAT_Texture_Pick').click()
  const box = screen.getByRole('dialog')
  await box.getByRole('option', { name: 'mine_a' }).dblClick()
  await expect.element(box).not.toBeInTheDocument()
  expect(sent('material/entry/set-texture')).toEqual([{ view: 0, file: 14, index: 1, texture: 'mine_a' }])
})

test('without a scan there is nothing to pick from', async () => {
  const props = fakeProps({
    14: [{ path: 'Samplers[0].Path', widget: text, value: ['x'], decorations: [custom('material-texture', 'x')] }],
  })
  const { page, sent } = await setup(Textures, {
    ...props.handlers,
    'material/textures/find': ({ name }) => ({ name, containers: [], link: null }),
    'material/textures/scan': () => ({ scannedAt: '2026-12-25T01:00:00Z', isStale: false, names: 2 }),
  })
  await expect.element(page.getByText('MAT_Texture_Preview_Needs_Scan')).toBeVisible()
  await page.getByText('Samplers[0].Path', { exact: true }).click({ button: 'right' })
  await expect.element(item('MAT_Texture_Pick')).toHaveAttribute('aria-disabled', 'true')
  await item('MAT_Texture_Scan').click()
  await vi.waitFor(() => expect(sent('material/textures/scan')).toHaveLength(1))
})

test('a search, and an edit of all that it found', async () => {
  let round = 0
  const { page, sent } = await setup(Search, {
    'material/search': () => ({
      total: 30000,
      materials: 9,
      params: 7,
      paths: 0,
      hits: [{ file: 13, entry: 'g_Blend', label: `Body · g_Blend = ${round++}` }],
    }),
    'material/search/edit-values': () => ({ changed: 6, skipped: 1 }),
  })
  const start = page.getByRole('button', { name: 'MAT_SearchTool_Search', exact: true })
  await expect.element(start).toBeDisabled()
  await page.getByRole('textbox', { name: 'MAT_SearchTool_Entry_Header' }).fill('blend')
  await page.getByRole('radio', { name: 'MAT_SearchTool_Scope_Binder' }).click()
  await start.click()
  await expect.element(page.getByText('30000 results in 9 materials')).toBeVisible()
  await expect.element(page.getByText('The first 1')).toBeVisible()
  expect(sent('material/search')).toMatchObject([{ view: 0, binder: 12, query: { entry: 'blend', value: '' } }])

  await page.getByRole('button', { name: 'Body · g_Blend = 0' }).click()
  await vi.waitFor(() =>
    expect(sent('material/view/search')).toEqual([{ view: 0, section: null, text: 'g_Blend', exact: false }]),
  )
  expect(sent('material/view/select-file')).toEqual([{ view: 0, file: 13 }])

  await expect.element(page.getByText('Edit 7 values')).toBeVisible()
  await page.getByRole('textbox', { name: 'MAT_SearchTool_Value_Header' }).last().fill('0.5')
  await page.getByRole('button', { name: 'MAT_SearchTool_Apply' }).click()
  await expect.element(page.getByText('Changed 6, left 1')).toBeVisible()
  expect(sent('material/search/edit-values')).toEqual([{ view: 0, operation: 'set', input: '0.5' }])
  await expect.element(page.getByRole('button', { name: 'Body · g_Blend = 1' })).toBeVisible()

  await button('MAT_SearchTool_Clear').click()
  await expect.element(page.getByText('MAT_SearchTool_Not_Run')).toBeVisible()
})

test('Enter searches too', async () => {
  const { page, sent } = await setup(Search, {
    'material/search': () => ({
      total: 1,
      materials: 1,
      params: 0,
      paths: 0,
      hits: [{ file: 13, entry: null, label: 'Body' }],
    }),
  })
  await page.getByRole('textbox', { name: 'MAT_SearchTool_Material_Header' }).fill('body')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByRole('button', { name: 'Body' })).toBeVisible()
  expect(sent('material/search')).toMatchObject([{ binder: null, query: { material: 'body' } }])
})

test('the models that use a material', async () => {
  let scannedAt: string | null = null
  const { page, changed } = await setup(UsedBy, {
    'material/usage': () => ({ scannedAt, isStale: true, containers: 4, flvers: 5 }),
    'material/usage/scan': () => {
      scannedAt = '2026-12-25T01:00:00Z'
      return { scannedAt, isStale: false, containers: 4, flvers: 5 }
    },
    'material/usage/of': () => [
      { container: '/chr/c1000.chrbnd.dcx', container_name: 'c1000', kind: 'Character', flver: 'c1000' },
      { container: '/parts/bd.partsbnd.dcx', container_name: 'bd', kind: 'Part', flver: 'bd_a' },
    ],
  })
  await expect.element(page.getByText('MAT_UsedByTool_Needs_Scan')).toBeVisible()
  await page.getByRole('button', { name: 'MAT_UsedBy_Scan', exact: true }).click()
  await expect.element(page.getByRole('button', { name: 'MAT_UsedBy_Scan', exact: true })).toBeVisible()
  changed()
  await expect.element(page.getByText('Rock: 2 models')).toBeVisible()
  await expect.element(page.getByRole('button', { name: 'Character: c1000', exact: true })).toBeVisible()
  await expect.element(page.getByRole('button', { name: 'Part: bd · bd_a' })).toBeVisible()
  await expect.element(page.getByText('MAT_UsedBy_Stale')).toBeVisible()
})

test('the shader, its slots and what is missing', async () => {
  const shader: MaterialShader = {
    name: 'M[AMSN]',
    isKnown: true,
    deformer: 'Sway',
    slots: [
      { slot: 0, sampler: 'Albedo', group: '1', tilingParam: 'g_Tile', tiling: '2, 2', uvSet: '0', uses: ['Colour'] },
      { slot: 3, sampler: null, group: null, tilingParam: null, tiling: null, uvSet: null, uses: [] },
    ],
    version: 1,
    docs: [12],
  }
  const { page, sent } = await setup(Shader, {
    'material/shader': () => shader,
    'material/entries/add-missing': nothing,
  })
  await expect.element(page.getByText('Shader: M[AMSN]')).toBeVisible()
  await expect.element(page.getByText('Moved by Sway')).toBeVisible()
  await expect.element(page.getByRole('cell', { name: 'Albedo' })).toBeVisible()
  await expect.element(page.getByRole('cell', { name: '1 (2, 2)' })).toBeVisible()
  await expect.element(page.getByText('MAT_Shader_No_Sampler')).toBeVisible()
  await expect.element(page.getByText('1 params and 0 samplers')).toBeVisible()
  await page.getByRole('button', { name: 'MAT_Shader_Add_Missing' }).click()
  expect(sent('material/entries/add-missing')).toEqual([{ view: 0, file: 14 }])
})

test('the problems of a binder', async () => {
  const { page, sent } = await setup(Check, {
    'material/check': () => ({
      checked: 11,
      errors: 1,
      problems: [
        { file: 13, shortName: 'Body', severity: 'error', text: 'Type None', target: 'g_Bad' },
        { file: 14, shortName: 'Rock', severity: 'warning', text: 'No name', target: '' },
      ],
    }),
  })
  await page.getByRole('radio', { name: 'MAT_CheckTool_Scope_Binder' }).click()
  await page.getByRole('button', { name: 'MAT_CheckTool_Run' }).click()
  await expect.element(page.getByText('11 checked, 1 errors, 1 warnings')).toBeVisible()
  expect(sent('material/check')).toEqual([{ scope: { kind: 'binder', binder: 12 } }])
  await page.getByRole('button', { name: /No name/ }).click()
  await vi.waitFor(() => expect(sent('material/view/select-file')).toEqual([{ view: 0, file: 14 }]))
  expect(sent('material/view/search')).toEqual([])
})
