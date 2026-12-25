import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { Component } from 'svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { ModelCopyReport, ModelDummyPlan } from '../../../bindings/ed-model/transfer_export'
import Panel from '../Panel.test.svelte'
import { sharedOf } from '../ui/shared.svelte'
import DataTransfer from './DataTransfer.svelte'
import Dummies from './Dummies.svelte'
import { someOf, wholeNumber } from './state.svelte'
import UsedBy from './UsedBy.svelte'

setTexts({
  MODEL_Transfer_Copy: 'Copy {0} dummies and {1} materials into {2}',
  MODEL_Transfer_Import: 'Import {0} dummies and {1} materials into {2}',
  MODEL_Transfer_Done: 'Added {0} dummies, added {1} and replaced {2} materials, and added {3} lists in {4}.',
  MODEL_Transfer_Will_Skip: 'Without {0} dummies: {1}',
  MODEL_Transfer_Missing_Bones_Skip: 'Missing {0}: {1}',
  MODEL_Transfer_Missing_Bones_Top: 'Top level {0}: {1}',
  MODEL_Transfer_Export_Count: '{0} dummies and {1} materials',
  MODEL_Transfer_Import_Summary: '{0}: from {1} ({2}), {3} and {4}',
  MODEL_Transfer_Import_Other_Game: 'From {0}, not {1}',
  MODEL_ModelExport_Flver_Mesh_Entry: 'Mesh {0}: {1} [{2}]',
  MODEL_ModelExport_Flver_Current_Source_FLVER: 'Source: {0}',
  MODEL_Dummy_Tool_Select_Query: 'Select {0}',
  MODEL_Dummy_Tool_Preview: '{0} of {1} change: {2}',
  MODEL_Dummy_Tool_Out_Of_Range: '{0} out of range',
  MODEL_Dummy_Tool_Apply: 'Apply {0}',
  MODEL_InstanceFinder_Result_Summary: '{0} parts in {1} maps',
  PROPS_Invalid_Integer: '"{0}" is no number',
})

const nothing = () => null
const source = {
  id: 7,
  file: 2,
  fileName: 'c1010',
  name: 'c1010',
  models: ['c1010', 'c1010_1'],
  dummies: [
    { id: 100, text: '[100] Master / Hand' },
    { id: 220, text: '[220] Wing / -' },
    { id: 221, text: '[221] Wing / Wing' },
  ],
  materials: ['Skin (a.mtd, 1 textures)', 'Cloth (b.mtd, 2 textures)'],
}
const report: ModelCopyReport = {
  dummies: 2,
  materialsAdded: 1,
  materialsReplaced: 0,
  gxLists: 0,
  skipped: ['[220] needs bone Wing'],
  missingBones: ['Wing'],
}

// What a view has is kept outside of its tools, so that each test has a project of its own
let project = 1900
async function setup(of: Component<Record<string, never>>, more: MockHandlers = {}) {
  await screen.viewport(900, 750)
  const lists = fakeLists({
    'model/pick-file': [
      { id: 2, cells: ['c1010', '/chr/c1010.chrbnd.dcx'] },
      { id: 3, cells: ['c1011', '/chr/c1011.chrbnd.dcx'] },
    ],
    'model/used-by': [
      { id: 0, cells: ['m10_00_00_00', 'Castle', '2', 'map/load/m10_00_00_00'], open: false },
      { id: 5, cells: ['c1000_0001', 'Enemy', 'map/select/m10_00_00_00/c1000_0001/Part'], depth: 1 },
    ],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'model/view/file': () => ({ file: null, models: null, error: null, asked: null, hasAssets: true }),
    'settings/get': () => ({
      ModelExport_Output_Directory: '/models',
      ModelExport_ForwardAxis: 4,
      ModelExport_UpAxis: 2,
    }),
    'settings/set': nothing,
    'model/transfer/target': () => ({
      name: 'c1000',
      dummies: 3,
      materials: 2,
      selectedDummies: 1,
      selectedMaterials: 0,
    }),
    'model/transfer/source': nothing,
    'model/transfer/loaded': nothing,
    'model/transfer/plan': () => report,
    'model/transfer/copy': () => report,
    ...more,
  })
  const own = ++project
  const page = await render(Panel, { of, project: own })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  const textbox = (name: string) => page.getByRole('textbox', { name, exact: true })
  const box = (name: string) => page.getByRole('checkbox', { name, exact: true })
  const tab = (name: string) => page.getByRole('tab', { name: `MODEL_Transfer_Tab_${name}` }).click()
  const choose = async (combo: string, option: string) => {
    await page.getByRole('combobox', { name: new RegExp(`^${combo}`) }).click()
    await screen.getByRole('option', { name: option, exact: true }).click()
  }
  return { mock, page, sent, button, textbox, box, tab, choose, project: own }
}

test('numbers and lists', () => {
  expect(['12', ' -5 ', '+7', '', '1.5', 'x', '2147483648', '-2147483648'].map(wholeNumber)).toEqual([
    12,
    -5,
    7,
    undefined,
    undefined,
    undefined,
    undefined,
    -2147483648,
  ])
  expect(someOf(['a', 'b'])).toBe('a, b')
  expect(someOf([...'abcdefgh'])).toBe('a, b, c, d, e, f (+2)')
})

test('ticked objects of another model are copied', async () => {
  let picked = false
  const { page, sent, button, textbox, box, choose } = await setup(DataTransfer, {
    'model/transfer/source': () => (picked ? source : null),
    'model/transfer/pick': () => ((picked = true), null),
    'model/transfer/find-dummies': () => [1, 2],
  })
  await expect.element(page.getByText('MODEL_Transfer_Source_None')).toBeVisible()
  await textbox('MODEL_Transfer_Source_Header').fill('c10')
  await button('c1010').click()
  await expect.element(box('[100] Master / Hand')).toBeVisible()
  expect(sent('model/transfer/pick')).toEqual([{ view: 0, file: 2, name: null }])
  const copy = 'Copy 0 dummies and 0 materials into c1000'
  await expect.element(button(copy)).toBeDisabled()

  // All means all that are shown, and what the filter hides stays ticked
  await box('[100] Master / Hand').click()
  await textbox('MODEL_Transfer_Export_Dummies').fill('220-221')
  await userEvent.keyboard('{Tab}')
  await expect.element(box('[100] Master / Hand')).not.toBeInTheDocument()
  await button('MODEL_Transfer_Tick_All').first().click()
  await box('[221] Wing / Wing').click()
  await box('Skin (a.mtd, 1 textures)').click()
  await expect.element(page.getByText('Missing 1: Wing')).toBeVisible()
  await expect.element(page.getByText('Without 1 dummies: [220] needs bone Wing')).toBeVisible()

  await choose('MODEL_Transfer_Missing_Label', 'MODEL_Transfer_Missing_Top')
  await expect.element(page.getByText('Top level 1: Wing')).toBeVisible()
  await textbox('MODEL_Transfer_Ref_Offset_Label').fill('ten')
  await userEvent.keyboard('{Tab}')
  await expect.element(page.getByText('"ten" is no number')).toBeVisible()
  await expect.element(button('Copy 2 dummies and 1 materials into c1000')).toBeDisabled()
  await textbox('MODEL_Transfer_Ref_Offset_Label').fill('10')
  await userEvent.keyboard('{Tab}')
  await button('Copy 2 dummies and 1 materials into c1000').click()
  await expect
    .element(page.getByText('Added 2 dummies, added 1 and replaced 0 materials, and added 0 lists in c1000.'))
    .toBeVisible()
  const from = { kind: 'Model', id: 7, dummies: [0, 1], materials: [0] }
  const options = { missingBone: 'TopLevel', idOffset: 10, materials: 'AddRenamed', copyGx: true }
  expect(sent('model/transfer/copy')).toEqual([{ view: 0, from, options }])

  // Places in another model are those of other objects
  await choose('MODEL_Transfer_Source_Header', 'c1010_1')
  await vi.waitFor(() => expect(sent('model/transfer/pick').at(-1)).toEqual({ view: 0, file: 2, name: 'c1010_1' }))
})

test('export to a file and to the clipboard', async () => {
  const { page, sent, button, box, tab } = await setup(DataTransfer, {
    'platform/pick-save-path': () => '/out/c1000.json',
    'model/transfer/export': ({ path }) => (path ? `Exported to ${path}` : 'Copied'),
  })
  await tab('Export')
  await expect.element(page.getByText('1 dummies and 0 materials')).toBeVisible()
  await button('MODEL_Transfer_Export').click()
  await expect.element(page.getByText('Exported to /out/c1000.json')).toBeVisible()
  await box('MODEL_Transfer_Export_Selected_Only').click()
  await box('MODEL_Transfer_Export_Dummies').click()
  await expect.element(page.getByText('0 dummies and 2 materials')).toBeVisible()
  await button('MODEL_Transfer_Export_Clipboard').click()
  await expect.element(page.getByText('Copied', { exact: true })).toBeVisible()
  expect(sent('model/transfer/export')).toEqual([
    { view: 0, selectedOnly: true, dummies: true, materials: true, path: '/out/c1000.json' },
    { view: 0, selectedOnly: false, dummies: false, materials: true, path: null },
  ])
})

test('import from a file and from the clipboard', async () => {
  let loads = 0
  const file = { id: 0, name: 'a.json', sourceModel: null, game: 'ER', otherGame: 'SDT', dummies: 4, materials: 0 }
  const { page, sent, button, tab } = await setup(DataTransfer, {
    'platform/pick-file': () => '/in/a.json',
    'model/transfer/loaded': () => (loads ? { ...file, id: loads } : null),
    'model/transfer/load': ({ path }) => {
      if (!path) throw new ApiError({ code: 'Invalid', message: 'It is empty', details: null })
      loads++
      return null
    },
  })
  await tab('Import')
  await expect.element(page.getByText('MODEL_Transfer_Import_None')).toBeVisible()
  await button('MODEL_Transfer_Import_Open').click()
  await expect.element(page.getByText('a.json: from ? (ER), 4 and 0')).toBeVisible()
  await expect.element(page.getByText('From ER, not SDT')).toBeVisible()
  await button('Import 4 dummies and 0 materials into c1000').click()
  await vi.waitFor(() => expect(sent('model/transfer/copy')).toMatchObject([{ from: { kind: 'File', id: 1 } }]))
  // What was loaded stays when the next one can't be read
  await button('MODEL_Transfer_Import_Clipboard').click()
  await expect.element(page.getByText('It is empty')).toBeVisible()
  await expect.element(page.getByText('a.json: from ? (ER), 4 and 0')).toBeVisible()
})

test('a model as an OBJ file', async () => {
  let from: string | undefined
  const { page, sent, button, box, tab, textbox, choose } = await setup(DataTransfer, {
    'model/obj/source': () =>
      from
        ? {
            id: from.length,
            name: from,
            meshes: [
              { material: 'Skin', vertices: 3 },
              { material: 'Cloth', vertices: 4 },
            ],
          }
        : null,
    'model/obj/use-shown': () => ((from = 'c1000'), null),
    'model/obj/pick': () => ((from = 'c1011_1'), null),
    'model/obj/export': () => 'Exported it',
    'platform/pick-folder': () => '/other',
  })
  await tab('Obj')
  await expect.element(button('MODEL_ModelExport_GenerateOBJ_Action')).toBeDisabled()
  await button('MODEL_ModelExport_Select_Current_Flver_Action').click()
  await expect.element(page.getByText('Source: c1000')).toBeVisible()
  await box('Mesh 0: Skin [3]').click()
  await button('MODEL_ModelExport_GenerateOBJ_Action').click()
  await expect.element(page.getByText('Exported it')).toBeVisible()
  expect(sent('model/obj/export')).toEqual([{ view: 0, id: 5, without: [0] }])

  await button('MODEL_ModelExport_Select_Flver_Action').click()
  await textbox('MODEL_ModelExport_Select_Flver_Action').fill('c1011')
  await button('c1011').click()
  await expect.element(page.getByText('Source: c1011_1')).toBeVisible()
  await expect.element(box('Mesh 0: Skin [3]')).toBeChecked()

  await choose('MODEL_ModelExport_UpAxis_Header', 'MODEL_ModelExport_Axis_NegZ')
  await button('MODEL_ModelExport_SetOutputDirectory').click()
  await box('MODEL_ModelExport_Mirror_X').click()
  await vi.waitFor(() =>
    expect(sent('settings/set')).toEqual([
      { values: { ModelExport_UpAxis: 5 } },
      { values: { ModelExport_Output_Directory: '/other' } },
      { values: { ModelExport_MirrorX: true } },
    ]),
  )
})

test('dummies by their reference IDs', async () => {
  const plan: ModelDummyPlan = { targets: 2, changes: 2, examples: [[100, 200]], outOfRange: 0, shared: 0 }
  const { page, sent, button, textbox, choose, project } = await setup(Dummies, {
    'model/dummies/state': ({ ids }) => ({ count: 3, matching: ids ? 2 : 0, selected: 1, selectedIds: [101] }),
    'model/dummies/select': nothing,
    'model/dummies/plan': ({ value }) => (value > 32000 ? { ...plan, outOfRange: 2 } : plan),
    'model/dummies/change': () => 2,
  })
  await expect.element(button('Select 0')).toBeDisabled()
  await textbox('MODEL_Dummy_Tool_Select_Header').fill('100')
  await userEvent.keyboard('{Tab}')
  await button('Select 2').click()
  await button('MODEL_Dummy_Tool_Select_Same').click()
  await vi.waitFor(() =>
    expect(sent('model/dummies/select')).toEqual([
      { view: 0, ids: '100' },
      { view: 0, ids: '101' },
    ]),
  )
  await vi.waitFor(() => expect(sharedOf(project).wanted[0]).toBe(true))

  await expect.element(page.getByText('2 of 2 change: 100 → 200')).toBeVisible()
  await textbox('MODEL_Dummy_Tool_Operation_Offset').fill('32700')
  await userEvent.keyboard('{Tab}')
  await expect.element(page.getByText('2 out of range')).toBeVisible()
  await expect.element(button('Apply 2')).toBeDisabled()
  await textbox('MODEL_Dummy_Tool_Operation_Offset').fill('100')
  await choose('MODEL_Dummy_Tool_Change_Header: MODEL_Dummy_Tool_Scope_Selected', 'MODEL_Dummy_Tool_Scope_Query')
  await textbox('MODEL_Dummy_Tool_Scope_Query').fill('100-101')
  await userEvent.keyboard('{Tab}')
  await button('Apply 2').click()
  const targets = { kind: 'WithIds', ids: '100-101' }
  await vi.waitFor(() =>
    expect(sent('model/dummies/change')).toEqual([{ view: 0, targets, operation: 'Offset', value: 100 }]),
  )
})

test('a model without dummies', async () => {
  let count: number | undefined
  const state = () => (count === undefined ? null : { count, matching: 0, selected: 0, selectedIds: [] })
  const { page, mock, project } = await setup(Dummies, { 'model/dummies/state': state, 'model/dummies/plan': nothing })
  await expect.element(page.getByText('MODEL_Dummy_Tool_No_Model')).toBeVisible()
  count = 0
  mock.emit({ kind: 'view-changed', project, editor: 'model', view: 0, change: 'Active' })
  await expect.element(page.getByText('MODEL_Dummy_Tool_No_Dummies')).toBeVisible()
})

test('the maps are read once, and a part leads to its map', async () => {
  let reads = 0
  const { page, sent, button, box, textbox } = await setup(UsedBy, {
    'model/used-by/name': () => 'c1000',
    'model/used-by/index': () => (reads ? { id: reads, parts: 9, maps: 2, models: 3 } : null),
    'model/used-by/read': () => ({ id: ++reads, parts: 9, maps: 2, models: 3 }),
    'model/used-by/found': ({ model }) => ({ id: reads, parts: model === 'none' ? 0 : 2, maps: 1, models: 1 }),
    'project/navigate': nothing,
  })
  await expect.element(page.getByText('MODEL_InstanceFinder_Not_Searched')).toBeVisible()
  await button('MODEL_InstanceFinder_Use_Loaded').click()
  await expect.element(page.getByText('2 parts in 1 maps')).toBeVisible()
  expect(sent('model/used-by/read')).toEqual([{ vanilla: false }])

  await page.getByRole('treeitem').first().click()
  await userEvent.keyboard('{ArrowRight}')
  await vi.waitFor(() => expect(sent('list/refresh').at(-1)).toMatchObject({ args: { model: 'c1000', open: [0] } }))
  await button('c1000_0001').click()
  await vi.waitFor(() => expect(sent('project/navigate')).toEqual(['map/select/m10_00_00_00/c1000_0001/Part']))

  await box('MODEL_InstanceFinder_Checkbox_Loose_Name_Match').click()
  await textbox('MODEL_InstanceFinder_Model_Name_Header').fill('none')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('MODEL_InstanceFinder_No_Results')).toBeVisible()
  expect(sent('model/used-by/found').at(-1)).toEqual({ vanilla: false, model: 'none', loose: true })
  expect(reads).toBe(1)
  await button('MODEL_InstanceFinder_Refresh_Action').click()
  await vi.waitFor(() => expect(reads).toBe(2))
})
