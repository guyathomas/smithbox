import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { AtlasRegion } from '../../bindings/ed-map/actions'
import type { MapProperties } from '../../bindings/ed-map/properties'
import { projectApi } from '$lib/api'
import { sharedOf } from './ui/shared.svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeProps } from '$lib/props/testing'
import Panel from './Panel.test.svelte'
import './ui/panels'
import Properties from './ui/Properties.svelte'

setTexts({
  MAP_LightAtlas_Add_Entry_Region_Of: '{0} (offset {1}, scale {2})',
  MAP_LightAtlas_Add_Entry_Existing: 'Another entry in {0}',
  MAP_LightAtlas_Add_Entry_None: '{0} has no atlas in {1} for bake {2}',
  KIT_Toggle_Section: 'Show or hide {0}',
  MAP_ConnectCollision_Load_Target: 'Load {0}',
  MAP_List_Options: '{0}: options',
  MAP_List_Search: '{0}: search',
  MAP_Props_Copy_Vector: 'Copy {0}',
  MAP_Props_Paste_Vector: 'Paste {0}',
  MAP_Rename_References_Will_Break: '{0} references will break',
  MAP_Rename_Preview: '{0} references in {1} objects will be updated.',
  MAP_Vanilla_Compare_Modified: '{0} differ',
})

const A = 'm10_00_00_00'
const B = 'm60_44_50_00'
const changes = { docs: [], ids: 'All' as const, reveal: null, version: 1 }
const nothing = () => null
const button = (name: string) => screen.getByRole('button', { name, exact: true })
const menuItem = (name: string) => screen.getByRole('menuitem', { name, exact: true })

let project = 13800
async function setup(more: MockHandlers) {
  await screen.viewport(900, 750)
  const mock = mockBackend({
    'map/contents/set-visible': nothing,
    'map/select': nothing,
    'map/properties/info': () => summary,
    'settings/get': () => ({}),
    'settings/set': nothing,
    'platform/write-clipboard': nothing,
    ...more,
  })
  const id = ++project
  render(Panel, { of: Properties, project: id })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { id, mock, sent }
}

const summary: MapProperties = {
  search: '',
  exact: false,
  objects: [20],
  mixed: false,
  docs: [7],
  map: 7,
  mapName: A,
  mapAlias: 'Castle',
  first: {
    id: 20,
    kind: 'Part',
    typeName: 'Enemy',
    role: 'Enemy',
    name: 'c1000_9000',
    shownName: 'Ape',
    alias: 'Ape',
    parent: 90,
  },
  entry: true,
  canAddAtlas: false,
  rename: { hasModels: true, references: 0, referrers: 0, named: [] },
  community: '',
  shape: null,
  shapes: [],
}

test('a rename warns about affected fields and offers to update references', async () => {
  const grid = fakeProps({ 20: [] })
  const rename = {
    hasModels: true,
    references: 3,
    referrers: 2,
    named: ['Enemy c1000 › CollisionPartName → Collision h1000'],
  }
  const { sent } = await setup({
    ...grid.handlers,
    'map/properties/info': () => ({ ...summary, rename }),
  })
  await expect.element(screen.getByText('3 references will break')).toBeVisible()
  await screen.getByRole('button', { name: 'MAP_Rename_Enable_Referenced' }).click()
  await vi.waitFor(() =>
    expect(sent('settings/set')).toEqual([{ values: { MapEditor_Properties_Enable_Referenced_Rename: true } }]),
  )
})

test('a referenced rename counts fields separately from the objects that use them', async () => {
  const grid = fakeProps({ 20: [] })
  await setup({
    ...grid.handlers,
    'settings/get': () => ({ MapEditor_Properties_Enable_Referenced_Rename: true }),
    'map/properties/info': () => ({ ...summary, rename: { hasModels: true, references: 3, referrers: 2, named: [] } }),
  })
  await expect.element(screen.getByText('3 references in 2 objects will be updated.')).toBeVisible()
  expect(screen.getByRole('button', { name: 'MAP_Rename_Enable_Referenced' }).query()).toBeNull()
})

test('property summary commits to the original selection when leaving, and Escape cancels', async () => {
  const grid = fakeProps({ 20: [{ path: 'ModelName', widget: { kind: 'Text', multiline: false }, value: ['c1000'] }] })
  const { sent } = await setup({
    ...grid.handlers,
    'map/properties/info': () => summary,
    'map/object/rename': () => changes,
    'map/properties/community-name': nothing,
    'map/properties/search': nothing,
  })
  const name = screen.getByRole('textbox', { name: 'MAP_Props_Name', exact: true })
  await expect.element(name).toHaveValue('c1000_9000')
  await name.fill('c1000_9001')
  await userEvent.keyboard('{Escape}')
  expect(sent('map/object/rename')).toHaveLength(0)
  await name.fill('c1000_9002')
  await userEvent.keyboard('{Tab}')
  await vi.waitFor(() => expect(sent('map/object/rename')).toEqual([{ objects: [20], name: 'c1000_9002' }]))
  await expect.element(screen.getByText('ModelName', { exact: true })).toBeVisible()
  expect(sent('props/rows')[0]).toMatchObject({ target: { source: 'map/entity', objects: [20], view: 0 } })
  const community = screen.getByRole('textbox', { name: 'MAP_Props_Community' })
  await community.fill('Gate guard')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(sent('map/properties/community-name')).toEqual([{ object: 20, name: 'Gate guard' }]))
})

test('mixed properties never ask for editable fields', async () => {
  const { sent } = await setup({
    'map/properties/info': () => ({ ...summary, objects: [20, 21], mixed: true, rename: null }),
  })
  await expect.element(screen.getByText('MAP_Props_Mixed')).toBeVisible()
  expect(sent('props/rows')).toHaveLength(0)
  expect(screen.getByRole('textbox', { name: 'MAP_Props_Name' }).query()).toBeNull()
})

test('the properties panel frames a reference without selecting it, then follows its name', async () => {
  const grid = fakeProps({ 20: [] })
  const reference = { ...summary.first!, id: 53, name: 'h1000_0000', shownName: 'Collision' }
  const { sent } = await setup({
    ...grid.handlers,
    'settings/get': () => ({
      MapEditor_Properties_Display_Reference_Information: true,
      MapEditor_Properties_Display_Reference_Name: true,
    }),
    'map/properties/info': () => summary,
    'map/properties/related': () => null,
    'map/entities/references': () => ({ from: [{ name: 'CollisionName', objects: [reference] }], to: [] }),
    'map/properties/frame': nothing,
  })
  await expect.element(screen.getByText('CollisionName')).toBeVisible()
  await screen.getByRole('button', { name: 'MAP_Properties_GearMenu_Frame h1000_0000' }).click()
  await vi.waitFor(() => expect(sent('map/properties/frame')).toEqual([{ view: 0, object: 53 }]))
  expect(sent('map/select')).toHaveLength(0)
  await screen.getByRole('button', { name: 'h1000_0000', exact: true }).click()
  await vi.waitFor(() => expect(sent('map/select')).toEqual([{ view: 0, objects: [53], mode: 'Replace' }]))
})

test('the small base section previews a variation and offers reset after the preview', async () => {
  const grid = fakeProps({ 20: [] })
  const stamp = { view: 0, instance: 2, object: 20, source: [7, 1] as [number, number], target: null }
  let placed = false
  const { sent } = await setup({
    ...grid.handlers,
    'settings/get': () => ({ MapEditor_Properties_Display_Behavior_Information: true }),
    'map/properties/info': () => summary,
    'map/properties/related': () => ({
      stamp,
      jump: null,
      destination: null,
      collision: null,
      connection: null,
      bases: [{ base: B, alias: 'Fort', variation: 2, patterns: 3, placed }],
    }),
    'map/properties/base': ({ reset }) => {
      placed = !reset
      return null
    },
  })
  await screen.getByRole('button', { name: 'MAP_SmallBase_Preview' }).click()
  await screen.getByRole('button', { name: 'MAP_SmallBase_Reset' }).click()
  await vi.waitFor(() =>
    expect(sent('map/properties/base')).toEqual(
      [false, true].map((reset) => ({ stamp, base: B, variation: 2, reset })),
    ),
  )
})

test('a field mask commits its own section and the values seen when opening the picker', async () => {
  const values = { model: 'AEG099_600', objects: [[20, 101001]] }
  const sections = [
    {
      section: 2,
      current: 1,
      mixed: false,
      choices: [
        [1, 'Standing'],
        [20, 'Sitting'],
      ],
    },
  ]
  const ref = { ...summary.first!, id: 53, name: 'bridge', shownName: 'Bridge' }
  const grid = fakeProps({
    20: [
      {
        path: 'UnkModelMaskAndAnimID',
        widget: { kind: 'Number', step: null },
        value: ['101001'],
        decorations: [{ kind: 'Custom', name: 'map/mask', data: { values, sections } }],
      },
      {
        path: 'PartName',
        widget: { kind: 'Text', multiline: false },
        value: ['bridge'],
        decorations: [{ kind: 'Custom', name: 'map/object-link', data: { view: 0, info: ref, label: null } }],
      },
    ],
  })
  const { sent } = await setup({
    ...grid.handlers,
    'map/properties/info': () => summary,
    'map/properties/asset-mask': nothing,
    'map/properties/frame': nothing,
  })
  await screen.getByRole('combobox', { name: /MAP_Props_Pose/ }).click()
  await screen.getByRole('option', { name: /Sitting/ }).click()
  await vi.waitFor(() => expect(sent('map/properties/asset-mask')).toEqual([{ values, section: 2, mask: 20 }]))
  await screen.getByRole('button', { name: 'MAP_Properties_GearMenu_Frame bridge' }).click()
  await vi.waitFor(() => expect(sent('map/properties/frame')).toEqual([{ view: 0, object: 53 }]))
  expect(sent('map/select')).toHaveLength(0)
})

test('a mixed selection with writable names gets one rename and no field grid', async () => {
  const { sent } = await setup({
    'map/properties/info': () => ({
      ...summary,
      objects: [20, 21],
      mixed: true,
      rename: { ...summary.rename!, hasModels: false },
    }),
    'map/object/rename': () => changes,
  })
  const name = screen.getByRole('textbox', { name: 'MAP_Props_Name', exact: true })
  await expect.element(name).toHaveValue('')
  await name.click()
  await userEvent.tab()
  expect(sent('map/object/rename')).toEqual([])
  await name.fill('group')
  await userEvent.tab()
  await vi.waitFor(() => expect(sent('map/object/rename')).toEqual([{ objects: [20, 21], name: 'group' }]))
  expect(sent('props/rows')).toHaveLength(0)
  expect(button('MAP_Name_From_Model').query()).toBeNull()
  expect(screen.getByText('MAP_Vanilla_Compare_Header').query()).toBeNull()
})

test('empty selections offer no field edits', async () => {
  const { sent } = await setup({
    'map/properties/info': () => ({ ...summary, first: null, objects: [], entry: false, rename: null }),
  })
  await expect.element(screen.getByText('MAP_Props_No_Selection')).toBeVisible()
  expect(sent('props/rows')).toEqual([])
})

test('name from model and a shape choice apply to the selected object', async () => {
  const grid = fakeProps({ 20: [] })
  let region = false
  const { sent, mock, id } = await setup({
    ...grid.handlers,
    'map/properties/info': () =>
      region
        ? {
            ...summary,
            first: { ...summary.first!, kind: 'Region' as const },
            shape: 'Point',
            shapes: ['Point', 'Sphere'],
            rename: { ...summary.rename!, hasModels: false },
          }
        : summary,
    'map/object/rename-after-model': () => changes,
    'map/properties/shape': nothing,
  })
  await button('MAP_Name_From_Model').click()
  await vi.waitFor(() => expect(sent('map/object/rename-after-model')).toEqual([{ objects: [20] }]))
  region = true
  mock.emit({ kind: 'view-changed', project: id, editor: 'map', view: 0, change: 'Filter' })
  await screen.getByRole('combobox', { name: /^MAP_Props_Shape/ }).click()
  await screen.getByRole('option', { name: 'Sphere' }).click()
  await vi.waitFor(() => expect(sent('map/properties/shape')).toEqual([{ object: 20, shape: 'Sphere' }]))
})

const atlasPart: MapProperties = {
  ...summary,
  canAddAtlas: true,
  first: { ...summary.first!, typeName: 'MapPiece', role: 'MapPiece', name: 'm1_9000' },
}
const atlasFiles = [
  { node: 83, name: A + '_0002', bake: '0002', hasEntry: false },
  { node: 84, name: A + '_0000', bake: '0000', hasEntry: true },
]
const atlasRegions: AtlasRegion[] = [
  { entry: 71, partName: 'm1_0100', offset: [0, 0], scale: [1, 1] },
  { entry: 72, partName: 'm1_0101', offset: [0.11111, 0.5], scale: [0.25, 1] },
]
const lightAtlas = (field: string) =>
  screen.getByRole('combobox', { name: new RegExp('^MAP_LightAtlas_Add_Entry_' + field) })

test('a part uses bake 0000, the lowest available atlas and the last matching region', async () => {
  const { id, sent } = await setup({
    'map/properties/info': () => atlasPart,
    'map/light-atlas/files': () => atlasFiles,
    'map/light-atlas/textures': () => ({ model: 'm1', ids: [3, 6] }),
    'map/light-atlas/regions': () => atlasRegions,
    'map/light-atlas/apply': () => ({ ...changes, reveal: { editor: 'map', view: 0, objects: [88] } }),
  })
  await button('MAP_LightAtlas_Add_Entry').click()
  await expect.element(screen.getByRole('combobox', { name: /Entry_Atlas: 003$/ })).toBeVisible()
  await expect
    .element(screen.getByRole('combobox', { name: /Entry_Region: m1_0101 \(offset 0\.111, 0\.5, scale 0\.25, 1\)$/ }))
    .toBeVisible()
  await expect.element(screen.getByText('Another entry in ' + A + '_0000')).toBeVisible()
  await button('MAP_LightAtlas_Add_Entry_Apply').click()
  await vi.waitFor(() =>
    expect(sent('map/light-atlas/apply')).toEqual([
      { part: 20, model: 'm1', file: atlasFiles[1], atlasId: 3, region: atlasRegions[1] },
    ]),
  )
  await vi.waitFor(() => expect(sharedOf(id).wanted[0]).toEqual({ object: 88 }))
  expect(sent('map/select')).toEqual([])
})

test('changing the atlas or bake clears the old region and never adds a missing texture', async () => {
  const { sent } = await setup({
    'map/properties/info': () => atlasPart,
    'map/light-atlas/files': () => atlasFiles,
    'map/light-atlas/textures': ({ file }) => ({ model: 'm1', ids: file === 84 ? [3, 6] : [] }),
    'map/light-atlas/regions': ({ atlasId }) => (atlasId === 3 ? atlasRegions : []),
    'map/light-atlas/apply': () => changes,
  })
  await button('MAP_LightAtlas_Add_Entry').click()
  await expect.element(screen.getByRole('combobox', { name: /Entry_Region: m1_0101/ })).toBeVisible()
  await lightAtlas('File').click()
  await screen.getByRole('option', { name: A + '_0002' }).click()
  await expect.element(screen.getByText('m1 has no atlas in ' + A + ' for bake 0002')).toBeVisible()
  await expect.element(button('MAP_LightAtlas_Add_Entry_Apply')).not.toBeInTheDocument()
  await lightAtlas('File').click()
  await screen.getByRole('option', { name: A + '_0000' }).click()
  await lightAtlas('Atlas').click()
  await screen.getByRole('option', { name: '006' }).click()
  await expect
    .element(screen.getByRole('combobox', { name: /Entry_Region: MAP_LightAtlas_Add_Entry_Whole$/ }))
    .toBeVisible()
  await button('MAP_LightAtlas_Add_Entry_Apply').click()
  await vi.waitFor(() =>
    expect(sent('map/light-atlas/apply')).toEqual([
      { part: 20, model: 'm1', file: atlasFiles[1], atlasId: 6, region: null },
    ]),
  )
})

test('the picker keeps a chosen bake, atlas and region through edits and uses the latest UVs', async () => {
  let offset = 0
  const { id, mock, sent } = await setup({
    'map/properties/info': () => ({ ...atlasPart, docs: [7, 14] }),
    'map/light-atlas/files': () => atlasFiles,
    'map/light-atlas/textures': () => ({ model: 'm1', ids: [3, 6] }),
    'map/light-atlas/regions': () => [{ ...atlasRegions[0]!, offset: [offset, 0] }, atlasRegions[1]!],
    'map/light-atlas/apply': () => changes,
  })
  await button('MAP_LightAtlas_Add_Entry').click()
  await lightAtlas('File').click()
  await screen.getByRole('option', { name: A + '_0002' }).click()
  await lightAtlas('Atlas').click()
  await screen.getByRole('option', { name: '006' }).click()
  await lightAtlas('Region').click()
  await screen.getByRole('option', { name: /m1_0100/ }).click()
  const changed = (doc: number) =>
    mock.emit({
      kind: 'doc-changed',
      project: id,
      cause: { kind: 'Replace' },
      version: 2,
      docs: [doc],
      ids: 'All',
    })
  const before = sent('map/light-atlas/files').length
  changed(33)
  await new Promise((resolve) => requestAnimationFrame(resolve))
  expect(sent('map/light-atlas/files')).toHaveLength(before)
  offset = 0.75
  changed(14)
  await expect.element(screen.getByRole('combobox', { name: /Entry_Region: m1_0100 \(offset 0\.75, 0/ })).toBeVisible()
  await button('MAP_LightAtlas_Add_Entry_Apply').click()
  await vi.waitFor(() =>
    expect(sent('map/light-atlas/apply')).toEqual([
      { part: 20, model: 'm1', file: atlasFiles[0], atlasId: 6, region: { ...atlasRegions[0], offset: [0.75, 0] } },
    ]),
  )
})

test('a stale whole-texture choice refreshes the picker and waits for a new Apply', async () => {
  let model = 'm1'
  const { id, sent } = await setup({
    'map/properties/info': () => atlasPart,
    'map/light-atlas/files': () => atlasFiles,
    'map/light-atlas/textures': () => ({ model, ids: model === 'm1' ? [3, 6] : [9] }),
    'map/light-atlas/regions': () => atlasRegions,
    'map/light-atlas/apply': () => {
      if (model === 'm1') {
        model = 'm2'
        throw new Error('The model changed')
      }
      return changes
    },
  })
  await button('MAP_LightAtlas_Add_Entry').click()
  await lightAtlas('Atlas').click()
  await screen.getByRole('option', { name: '006' }).click()
  await lightAtlas('Region').click()
  await screen.getByRole('option', { name: /Entry_Whole/ }).click()
  await button('MAP_LightAtlas_Add_Entry_Apply').click()
  await expect.element(screen.getByRole('alert').getByText('The model changed')).toBeVisible()
  await expect.element(screen.getByRole('combobox', { name: /Entry_Atlas: 009$/ })).toBeVisible()
  expect(sharedOf(id).wanted[0]).toBeUndefined()
  expect(sent('map/light-atlas/apply')).toEqual([
    { part: 20, model: 'm1', file: atlasFiles[1], atlasId: 6, region: null },
  ])
  await button('MAP_LightAtlas_Add_Entry_Apply').click()
  await vi.waitFor(() =>
    expect(sent('map/light-atlas/apply')[1]).toEqual({
      part: 20,
      model: 'm2',
      file: atlasFiles[1],
      atlasId: 9,
      region: atlasRegions[1],
    }),
  )
})

test.each(['Position', 'Rotation', 'Scale'])('keeps a %s in settings to apply to other objects', async (path) => {
  const grid = fakeProps({
    20: [
      {
        path,
        widget: { kind: 'Vector', labels: ['X', 'Y', 'Z'], step: 0.1 },
        value: ['1', '2.5', '-3'],
        decorations: [{ kind: 'Custom', name: 'map/field', data: { type: 'Vector3', transform: true } }],
      },
    ],
  })
  const { sent } = await setup({ ...grid.handlers, 'map/object/apply-saved': () => changes })
  const open = () => screen.getByText(path, { exact: true }).click({ button: 'right' })
  await open()
  await menuItem('Copy ' + path).click()
  await vi.waitFor(() =>
    expect(sent('settings/set')).toEqual([{ values: { ['Saved' + path]: { X: 1, Y: 2.5, Z: -3 } } }]),
  )
  await open()
  await menuItem('Paste ' + path).click()
  await vi.waitFor(() => expect(sent('map/object/apply-saved')).toEqual([{ objects: [20], value: path }]))
})

test('properties options show and hide each object and configure the field list', async () => {
  const { sent } = await setup({ 'map/properties/info': () => ({ ...summary, mixed: true, objects: [20, 21] }) })
  const cog = () => button('MAP_Window_Properties: options').click()
  for (const option of ['Hide', 'Show']) {
    await cog()
    await menuItem('MAP_Properties_GearMenu_' + option).click()
  }
  await vi.waitFor(() =>
    expect(sent('map/contents/set-visible')).toEqual(
      [false, true].flatMap((visible) => [20, 21].map((object) => ({ view: 0, object, sameType: false, visible }))),
    ),
  )
  await cog()
  await menuItem('MAP_Properties_GearMenu_Properties_List').click()
  await screen.getByRole('menuitemcheckbox', { name: /Unknown_Properties/ }).click()
  await vi.waitFor(() =>
    expect(sent('settings/set')).toEqual([{ values: { MapEditor_Properties_Display_Unknown_Properties: true } }]),
  )
})

test('reference groups show each destination once with all field names', async () => {
  const grid = fakeProps({ 20: [] })
  const destination = { ...summary.first!, id: 51, name: 'bridge' }
  const { sent } = await setup({
    ...grid.handlers,
    'settings/get': () => ({
      MapEditor_Properties_Display_Reference_Information: true,
      MapEditor_Properties_Display_Reference_Name: true,
    }),
    'map/properties/related': () => null,
    'map/entities/references': () => ({
      from: ['PartName', 'TreasurePartName'].map((name) => ({ name, objects: [destination] })),
      to: [{ ...summary.first!, id: 52, name: 'chest' }],
    }),
  })
  const title = 'MAP_Properties_References_Header (1)'
  await expect.element(screen.getByRole('heading', { name: title })).toBeVisible()
  await expect.element(screen.getByText('PartName, TreasurePartName')).toBeVisible()
  await button('bridge').click()
  await vi.waitFor(() => expect(sent('map/select')).toEqual([{ view: 0, objects: [51], mode: 'Replace' }]))
  await button('Show or hide ' + title).click()
  await expect.element(button('bridge')).not.toBeInTheDocument()
  await expect.element(button('chest')).toBeVisible()
})

const stamp = { view: 0, instance: 2, object: 20, source: [7, 1] as [number, number], target: null }
const related = { stamp, jump: null, destination: null, collision: null, connection: null, bases: [] }
const destination = { name: 'm11_00_00_00', alias: 'City', exists: true, loaded: null }

test('a collision fits existing connections and checks targets before creating another one', async () => {
  const grid = fakeProps({ 20: [] })
  const { sent } = await setup({
    ...grid.handlers,
    'settings/get': () => ({ MapEditor_Properties_Display_Behavior_Information: true }),
    'map/properties/related': () => ({
      ...related,
      collision: {
        connections: [{ object: 40, name: 'h1_0001', target: B, mismatch: true }],
        suggestions: [destination],
      },
    }),
    'map/properties/connection-target': () => ({ destination, problem: null }),
    'map/properties/connection': nothing,
  })
  await button('MAP_ConnectCollision_Match_All').click()
  const create = button('MAP_ConnectCollision_Create')
  await expect.element(create).toHaveAttribute('aria-disabled', 'true')
  await screen.getByRole('combobox', { name: /^MAP_ConnectCollision_Create_Suggestions/ }).click()
  await screen.getByText(/m11_00_00_00\s+City/).click()
  await vi.waitFor(() => expect(sent('map/properties/connection-target')).toEqual([{ stamp, name: destination.name }]))
  await create.click()
  await vi.waitFor(() =>
    expect(sent('map/properties/connection')).toEqual([
      { stamp, change: { kind: 'MatchAll' } },
      { stamp, change: { kind: 'Create', name: destination.name } },
    ]),
  )
})

test('a connection loads the destination of the selected object', async () => {
  const grid = fakeProps({ 20: [] })
  const { sent } = await setup({
    ...grid.handlers,
    'settings/get': () => ({ MapEditor_Properties_Display_Behavior_Information: true }),
    'map/properties/related': () => ({
      ...related,
      connection: {
        destination,
        collisionName: 'h1',
        collision: null,
        mismatch: false,
        groups: 0,
        loadLevel: null,
        loadProblem: false,
        gate: 'Always works',
        targets: 1,
        areas: 1,
        maxTargets: 16,
        maxAreas: 4,
        reciprocal: null,
      },
    }),
    'map/properties/connection': nothing,
  })
  await expect.element(screen.getByText('Always works')).toBeVisible()
  await expect.element(screen.getByText('MAP_ConnectCollision_Collision_Missing')).toBeVisible()
  await button('Load m11_00_00_00').click()
  await vi.waitFor(() => expect(sent('map/properties/connection')).toEqual([{ stamp, change: { kind: 'Load' } }]))
})

test('comparison reads the game on demand and can revert a field or the whole object', async () => {
  const grid = fakeProps({ 20: [] })
  let read = false
  const { sent } = await setup({
    ...grid.handlers,
    'map/vanilla/read': () => (read = true),
    'map/vanilla/compare': () => ({
      status: read ? ('Modified' as const) : ('None' as const),
      fields: [{ path: 'EntityID', current: '5', vanilla: '0', canRevert: true }],
    }),
    'map/vanilla/revert': () => changes,
  })
  await expect.element(screen.getByText('MAP_Vanilla_Compare_Header')).toBeVisible()
  expect(sent('map/vanilla/read')).toEqual([])
  expect(sent('map/vanilla/compare')).toEqual([])
  await button('Show or hide MAP_Vanilla_Compare_Header').click()
  await vi.waitFor(() => expect(sent('map/vanilla/compare')).toEqual([{ object: 20 }]))
  await expect.element(screen.getByText('1 differ')).toBeVisible()
  expect(sent('map/vanilla/read')).toEqual([{ map: 7 }])
  await button('MAP_Vanilla_Compare_Revert').click()
  await button('MAP_Vanilla_Compare_Revert_Object').click()
  await vi.waitFor(() =>
    expect(sent('map/vanilla/revert')).toEqual([
      { objects: [20], paths: ['EntityID'] },
      { objects: [20], paths: null },
    ]),
  )
})

test('comparison waits for the same original file that Contents started reading', async () => {
  const grid = fakeProps({ 20: [] })
  let finish!: (value: boolean) => void
  const original = new Promise<boolean>((resolve) => (finish = resolve))
  const { id, sent } = await setup({
    ...grid.handlers,
    'map/vanilla/read': () => original,
    'map/vanilla/compare': () => ({ status: 'Unchanged' as const, fields: [] }),
  })
  const loading = sharedOf(id).readVanilla(projectApi(id), 7)
  await button('Show or hide MAP_Vanilla_Compare_Header').click()
  await expect.element(button('Show or hide MAP_Vanilla_Compare_Header')).toHaveAttribute('aria-pressed', 'true')
  expect(sent('map/vanilla/compare')).toEqual([])
  finish(true)
  await loading
  await expect.element(screen.getByText('MAP_Vanilla_Compare_Unchanged')).toBeVisible()
  expect(sent('map/vanilla/read')).toEqual([{ map: 7 }])
})

test('framing follows the selected view and is disabled without a live canvas', async () => {
  const { sent, id } = await setup({
    ...fakeProps({ 20: [] }).handlers,
    'map/viewport/frame': nothing,
  })
  const frame = menuItem('MAP_Properties_GearMenu_Frame')
  const cog = () => button('MAP_Window_Properties: options').click()
  const shared = sharedOf(id)
  shared.activeViewport[1] = 32
  await cog()
  await expect.element(frame).toHaveAttribute('aria-disabled', 'true')
  await userEvent.keyboard('{Escape}')
  shared.activeViewport[0] = 40
  await cog()
  await frame.click()
  await vi.waitFor(() => expect(sent('map/viewport/frame')).toEqual([{ viewport: 40, scope: 'Selection' }]))
})

test('a failed comparison shows the read error and retries without comparing an unloaded map', async () => {
  let reads = 0
  const { sent } = await setup({
    ...fakeProps({ 20: [] }).handlers,
    'map/vanilla/read': () => {
      if (++reads === 1) throw new Error('Could not read original map')
      return true
    },
    'map/vanilla/compare': () => ({ status: 'Unchanged' as const, fields: [] }),
  })
  await button('Show or hide MAP_Vanilla_Compare_Header').click()
  await expect.element(screen.getByRole('alert').getByText('Could not read original map')).toBeVisible()
  expect(sent('map/vanilla/compare')).toEqual([])
  await screen.getByRole('button', { name: /EDITOR_Fault_Retry/ }).click()
  await expect.element(screen.getByText('MAP_Vanilla_Compare_Unchanged')).toBeVisible()
  expect(reads).toBe(2)
  expect(sent('map/vanilla/compare')).toEqual([{ object: 20 }])
})
