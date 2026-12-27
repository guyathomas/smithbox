import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { Compared } from '../../bindings/ed-map/check-search'
import type { EntityInfo } from '../../bindings/ed-map/entities'
import type { Connections, MapPropertiesInfo } from '../../bindings/ed-map/props'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeProps } from '$lib/props/testing'
import Panel from './Panel.test.svelte'
import './ui/panels'
import Properties from './ui/Properties.svelte'

setTexts({
  KIT_Toggle_Section: 'Show or hide {0}',
  MAP_ConnectCollision_Collision_Header: 'Connections ({0})',
  MAP_ConnectCollision_Load_Target: 'Load {0}',
  MAP_List_Options: '{0}: options',
  MAP_List_Search: '{0}: search',
  MAP_Properties_Copy: 'Copy {0}',
  MAP_Properties_Go_To_Atlas_Entry_Of: 'Entry {0} : {1}',
  MAP_Properties_Paste: 'Paste {0}',
  MAP_Rename_Preview: '{0} references in {1}',
  MAP_Rename_Preview_More: 'and {0} more',
  MAP_Rename_References_Will_Break: '{0} will break',
  MAP_Vanilla_Compare_Modified: '{0} differ',
  MAP_Vanilla_Compare_Revert_TT: 'Revert {0}',
})

const A = 'm10_00_00_00'
const one: MapPropertiesInfo = {
  objects: [20],
  typeName: 'Asset',
  typeHelp: 'A thing',
  isTooMany: false,
  map: A,
  mapAlias: 'Castle',
  naming: {
    name: 'AEG099_610_9000',
    community: '',
    hasModels: true,
    references: 3,
    referrers: 2,
    named: ['Treasure t › TreasurePartName → Asset AEG099_610_9000'],
  },
  canCompare: true,
  search: '',
  exact: false,
  docs: [9],
}
const none: Connections = { target: null, connect: null, collision: null, bases: [], params: [] }
const changes = { docs: [], ids: 'All' as const, reveal: null, version: 1 }
const nothing = () => null
const entity = (id: number, name: string): EntityInfo => ({
  id,
  kind: 'Event',
  typeName: 'Treasure',
  role: null,
  name,
  shownName: name,
  alias: null,
  parent: 90,
})
const field = (name: string, saved: string | null = null) => ({
  kind: 'Custom' as const,
  name: 'map/field',
  data: { name, type: 'Vector3', saved, about: null, field: name, value: '1,2.5,3' },
})

let project = 1500
async function setup(info: Partial<MapPropertiesInfo> = {}, more: MockHandlers = {}, settings: object = {}) {
  await screen.viewport(900, 750)
  const props = fakeProps({
    20: [
      {
        path: 'Position',
        value: ['1', '2.5', '3'],
        widget: { kind: 'Vector', labels: ['X', 'Y', 'Z'], step: null },
        decorations: [field('Position', 'Position')],
      },
      {
        path: 'ModelName',
        widget: { kind: 'Text', multiline: false },
        value: ['AEG099_610'],
        decorations: [
          {
            kind: 'Custom',
            name: 'map/light-atlas',
            data: [
              { object: 50, file: 'm10_0000', material: 'wall' },
              { object: 51, file: 'm10_0000', material: 'floor' },
            ],
          },
        ],
      },
      {
        path: 'Mask',
        widget: { kind: 'Text', multiline: false },
        value: ['101001'],
        decorations: [
          {
            kind: 'Custom',
            name: 'map/asset-mask',
            data: [
              {
                label: 'Form',
                current: '101001',
                none: '1001',
                options: [
                  { value: '101001', name: 'Naked', part: 10 },
                  { value: '201001', name: 'Clothed', part: 20 },
                ],
              },
            ],
          },
        ],
      },
      {
        path: 'Shape',
        widget: { kind: 'Group' },
        value: ['Point'],
        decorations: [{ kind: 'Custom', name: 'map/type', data: ['Point', 'Sphere'] }],
      },
    ],
  })
  const mock = mockBackend({
    ...props.handlers,
    'map/properties/info': () => ({ ...one, ...info }),
    'map/properties/connections': () => none,
    'map/properties/search': nothing,
    'map/entities/references': () => ({ from: [], to: [] }),
    'map/object/rename': () => changes,
    'map/object/rename-after-model': () => changes,
    'map/object/set-community-name': nothing,
    'map/object/apply-saved': () => changes,
    'map/contents/set-visible': nothing,
    'map/select': nothing,
    'map/load-all': nothing,
    'settings/get': () => ({
      MapEditor_Properties_Enable_Referenced_Rename: true,
      MapEditor_Properties_Display_Behavior_Information: true,
      MapEditor_Properties_Display_Reference_Information: true,
      ...settings,
    }),
    'settings/set': nothing,
    'platform/write-clipboard': nothing,
    ...more,
  })
  const id = ++project
  render(Panel, { of: Properties, project: id })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { id, mock, props, sent }
}
const button = (name: string | RegExp) => screen.getByRole('button', { name })
const menuItem = (name: string | RegExp) => screen.getByRole('menuitem', { name })
const text = (name: string) => screen.getByText(name, { exact: true })

test('the top shows the names, and a new name applies when it is left', async () => {
  const { sent } = await setup()
  const name = screen.getByRole('textbox', { name: 'MAP_Properties_Name' })
  await expect.element(name).toHaveValue('AEG099_610_9000')
  await expect.element(text('3 references in 2')).toBeVisible()
  await name.fill('body')
  expect(sent('map/object/rename')).toEqual([])
  await userEvent.tab()
  await vi.waitFor(() => expect(sent('map/object/rename')).toEqual([{ objects: [20], name: 'body' }]))
  const other = screen.getByRole('textbox', { name: 'MAP_Properties_Community_Name' })
  await other.fill('Body')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(sent('map/object/set-community-name')).toEqual([{ object: 20, name: 'Body' }]))
  await button('MAP_Name_From_Model').click()
  await vi.waitFor(() => expect(sent('map/object/rename-after-model')).toEqual([{ objects: [20] }]))
})

test('a name that references would lose says so', async () => {
  const { sent } = await setup({}, {}, { MapEditor_Properties_Enable_Referenced_Rename: false })
  await expect.element(screen.getByText(/3 will break/)).toBeVisible()
  await button('MAP_Rename_Enable_Referenced').click()
  await vi.waitFor(() =>
    expect(sent('settings/set')).toMatchObject([{ values: { MapEditor_Properties_Enable_Referenced_Rename: true } }]),
  )
})

test('several objects get one name, and those of several types have no fields', async () => {
  const { sent } = await setup({ objects: [20, 21], typeName: null })
  const name = screen.getByRole('textbox', { name: 'MAP_Properties_Name' })
  await expect.element(name).toHaveValue('')
  await name.click()
  await userEvent.tab()
  expect(sent('map/object/rename')).toEqual([])
  await name.fill('group')
  await userEvent.tab()
  await vi.waitFor(() => expect(sent('map/object/rename')).toEqual([{ objects: [20, 21], name: 'group' }]))
  await expect.element(text('MAP_Properties_Several_Types')).toBeVisible()
  expect(text('Position').query()).toBeNull()
  expect(text('MAP_Vanilla_Compare_Header').query()).toBeNull()
})

test('nothing is selected', async () => {
  await setup({ objects: [], typeName: null, naming: null })
  await expect.element(text('MAP_Properties_None')).toBeVisible()
})

test('a place is kept for other objects', async () => {
  const { sent } = await setup()
  await text('Position').click({ button: 'right' })
  await menuItem('Copy MAP_Properties_Position').click()
  await vi.waitFor(() =>
    expect(sent('settings/set')).toMatchObject([{ values: { SavedPosition: { X: 1, Y: 2.5, Z: 3 } } }]),
  )
  await text('Position').click({ button: 'right' })
  await menuItem('Paste MAP_Properties_Position').click()
  await vi.waitFor(() => expect(sent('map/object/apply-saved')).toEqual([{ objects: [20], value: 'Position' }]))
})

test('fields have choices of their own', async () => {
  const { props, sent } = await setup()
  await button('Entry m10_0000 : floor').click()
  await vi.waitFor(() => expect(sent('map/select')).toEqual([{ view: 0, objects: [51], mode: 'Replace' }]))
  await screen.getByRole('combobox', { name: /^Form/ }).click()
  await screen.getByText('20: Clothed').click()
  await vi.waitFor(() => expect(props.sent[0]?.edit).toMatchObject({ kind: 'Set', path: 'Mask', text: ['201001'] }))
  await screen.getByRole('combobox', { name: /^MAP_Properties_Shape_Type/ }).click()
  await text('Sphere').click()
  await vi.waitFor(() => expect(props.sent[1]?.edit).toMatchObject({ path: 'Shape', text: ['Sphere'] }))
})

test('the options show, hide and find the object', async () => {
  const { sent } = await setup()
  const cog = () => button('MAP_Window_Properties: options').click()
  await cog()
  await menuItem('MAP_Properties_GearMenu_Hide').click()
  await vi.waitFor(() =>
    expect(sent('map/contents/set-visible')).toEqual([{ view: 0, object: 20, sameType: false, visible: false }]),
  )
  await cog()
  await menuItem('MAP_Properties_GearMenu_Properties_List').click()
  await screen.getByRole('menuitemcheckbox', { name: /Unknown_Properties/ }).click()
  await vi.waitFor(() =>
    expect(sent('settings/set')).toMatchObject([{ values: { MapEditor_Properties_Display_Unknown_Properties: true } }]),
  )
})

test('references are listed once for each object', async () => {
  const from = [
    { name: 'TreasurePartName', objects: [entity(30, 'gold')] },
    { name: 'PartName', objects: [entity(30, 'gold')] },
  ]
  const { sent } = await setup({}, { 'map/entities/references': () => ({ from, to: [entity(31, 'chest')] }) })
  await expect.element(screen.getByRole('heading', { name: 'MAP_Properties_Referenced_By_Header (1)' })).toBeVisible()
  await button('Treasure chest').click()
  await vi.waitFor(() => expect(sent('map/select')).toEqual([{ view: 0, objects: [31], mode: 'Replace' }]))
  await button('Show or hide MAP_Properties_Referenced_By_Header (1)').click()
  await expect.element(button('Treasure gold')).not.toBeInTheDocument()
})

test('a collision gets a connect to a map', async () => {
  const connects = [{ object: 40, name: 'h1_0001', target: 'm11_00_00_00', fits: false }]
  const { sent } = await setup(
    {},
    {
      'map/properties/connections': () => ({ ...none, collision: { connects } }),
      'map/connect/suggestions': () => [{ name: 'm12_00_00_00', alias: 'Lake', state: 'Closed' as const }],
      'map/connect/problem': nothing,
      'map/connect/create': () => changes,
      'map/connect/fit': () => changes,
    },
  )
  await button('MAP_ConnectCollision_Match_All').click()
  await vi.waitFor(() => expect(sent('map/connect/fit')).toEqual([{ collision: 20, connects: [40] }]))
  await expect.element(button('MAP_ConnectCollision_Create')).toHaveAttribute('aria-disabled', 'true')
  await screen.getByRole('combobox', { name: /^MAP_ConnectCollision_Create_Target/ }).click()
  await screen.getByText('m12_00_00_00 Lake').click()
  await button('MAP_ConnectCollision_Create').click()
  await vi.waitFor(() => expect(sent('map/connect/create')).toEqual([{ collision: 20, target: 'm12_00_00_00' }]))
})

test('a connect loads the map it leads to', async () => {
  const connect = {
    target: { name: 'm11_00_00_00', alias: 'City', state: 'Closed' as const },
    collision: 'h1',
    collisionObject: null,
    fits: true,
    texts: [{ text: 'Always works', isWarning: false }],
    usage: { text: 'One of 16', isWarning: false },
    back: null,
  }
  const { sent } = await setup({}, { 'map/properties/connections': () => ({ ...none, connect }) })
  await expect.element(text('Always works')).toBeVisible()
  await expect.element(text('MAP_ConnectCollision_Collision_Missing')).toBeVisible()
  await button('Load m11_00_00_00').click()
  await vi.waitFor(() => expect(sent('map/load-all')).toEqual([{ view: 0, maps: ['m11_00_00_00'], preferred: null }]))
})

test('the comparison reads the map of the game when it is opened', async () => {
  let compared: Compared = { status: 'None', fields: [] }
  const { id, mock, sent } = await setup(
    {},
    {
      'map/vanilla/compare': () => compared,
      'map/vanilla/read': () => {
        compared = {
          status: 'Modified',
          fields: [{ path: 'EntityID', current: '5', vanilla: '0', canRevert: true }],
        }
        mock.emit({ kind: 'view-changed', project: id, editor: 'map', view: 0, change: 'Filter' })
        return true
      },
      'map/vanilla/revert': () => changes,
    },
  )
  await expect.element(text('MAP_Vanilla_Compare_Header')).toBeVisible()
  expect(sent('map/vanilla/compare')).toEqual([])
  await button('Show or hide MAP_Vanilla_Compare_Header').click()
  await expect.element(text('1 differ')).toBeVisible()
  await button('MAP_Vanilla_Compare_Revert').last().click()
  await button('MAP_Vanilla_Compare_Revert_Object').click()
  await vi.waitFor(() =>
    expect(sent('map/vanilla/revert')).toEqual([
      { objects: [20], paths: ['EntityID'] },
      { objects: [20], paths: null },
    ]),
  )
})
