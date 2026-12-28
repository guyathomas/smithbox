import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { Component } from 'svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts, type MenuItem } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { MapGroupsState, MapSelectionAbout } from '../../../bindings/ed-maptools/selection'
import Panel from '../Panel.test.svelte'
import { sharedOf } from '../ui/shared.svelte'
import { selectionActions, selectionItems } from './actions'
import GridDialog from './GridDialog.svelte'
import Groups from './Groups.svelte'
import MatchingDialog from './MatchingDialog.svelte'
import Selection from './Selection.svelte'
import { choicesOf, nextGrid } from './state.svelte'

setTexts({
  MAPSEL_Found: '{0} selected.',
  MAPSEL_Input: 'Condition {0}',
  MAP_Contents_Search_No_Property: 'No property {0}',
  MAP_SelectionGroups_Contents_Header: 'Contents ({0})',
})

const axes = { SnapPosition_X: true, SnapPosition_Y: false, SnapPosition_Z: true, RootAxis: 1 }
const grids = { Primary: axes, Secondary: { ...axes, RootAxis: 0 }, Tertiary: axes }
const about: MapSelectionAbout = { count: 1, hasModel: true, hasLayer: false, partner: 'Parts' }
const group = { id: 'guid', name: 'Camp', objects: ['c1000_9000', 'c1000_9001'] }
const groups: MapGroupsState = { map: 'm10', count: 2, hasSelection: true, group }

let project = 1900
async function setup(of: Component<Record<string, never>>, more: MockHandlers = {}) {
  await screen.viewport(900, 1000)
  const lists = fakeLists({
    'map/groups': [
      { id: 0, cells: ['Camp', '2', 'guid'], selected: true },
      { id: 1, cells: ['Gate', '5', 'other'] },
    ],
  })
  const nothing = () => null
  const mock = mockBackend({
    ...lists.handlers,
    'settings/get': () => ({ MapEditor_Grids: grids }) as never,
    'settings/set': nothing,
    'map/selection': () => ({ objects: [20], hasLights: false, hasOrder: true }),
    'map/selection/about': () => about,
    'map/selection/problems': () => [],
    'map/selection/matching': () => 4,
    'map/selection/like': () => 3,
    'map/selection/add-partners': () => 2,
    'map/selection/adjust-to-grid': nothing,
    'map/groups/state': () => groups,
    'map/groups/create': nothing,
    'map/groups/deselect': nothing,
    'map/groups/rename': nothing,
    'map/groups/delete': nothing,
    'map/groups/change-objects': nothing,
    'map/groups/select': () => [20, 21],
    'map/groups/show': nothing,
    'map/object/duplicate': nothing,
    'map/object/broken-references': () => ({ references: [], question: null }),
    'map/object/delete': nothing,
    ...more,
  })
  const own = ++project
  const onclose = vi.fn()
  const page = await render(Panel, { of, project: own, onclose })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  const choose = async (combo: string, option: string) => {
    await screen.getByRole('combobox', { name: new RegExp(`^${combo}`) }).click()
    await screen.getByRole('option', { name: option, exact: true }).click()
  }
  return { page, sent, button, choose, onclose, project: own, lists, mock }
}

test('conditions are added, joined and used by the button alone', async () => {
  const { page, sent, button, choose } = await setup(Selection, {
    'map/selection/problems': ({ inputs }) => (inputs.includes('prop:Nope:1') ? [{ NoProperty: 'Nope' }] : []),
  })
  await page.getByRole('textbox', { name: 'Condition 1' }).fill('prop:Nope:1')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('No property Nope')).toBeVisible()
  await expect.element(button('MAPSEL_Remove_Input')).toBeDisabled()
  await button('MAPSEL_Add_Input').click()
  await choose('MAPSEL_All', 'MAPSEL_Any')
  await page.getByRole('textbox', { name: 'Condition 2' }).fill('type:Enemy')
  expect(sent('map/selection/matching')).toEqual([])
  // The last field is still being typed in
  await button('MAPSEL_Select').click()
  await expect.element(page.getByText('4 selected.')).toBeVisible()
  expect(sent('map/selection/matching')).toEqual([{ view: 0, inputs: ['prop:Nope:1', 'type:Enemy'], any: true }])
  await button('MAPSEL_Remove_Input').click()
  await button('MAPSEL_Reset_Inputs').click()
  await expect.element(page.getByRole('textbox')).toHaveValue('')
})

test('what is like the selected object is selected if it has that', async () => {
  const { page, sent, button, choose } = await setup(Selection)
  await choose('MAPSEL_How', 'MAPSEL_By_Layer')
  await expect.element(button('MAPSEL_Select')).toHaveAttribute('aria-disabled', 'true')
  await choose('MAPSEL_How', 'MAPSEL_By_ModelName')
  await button('MAPSEL_Select').click()
  await expect.element(page.getByText('3 selected.')).toBeVisible()
  expect(sent('map/selection/like')).toEqual([{ view: 0, like: 'ModelName' }])

  await page.getByRole('tab', { name: 'MAPSEL_Tab_Collision' }).click()
  await button('MAPSEL_Partner_Parts').click()
  await vi.waitFor(() => expect(sent('map/selection/add-partners')).toEqual([{ view: 0 }]))
})

test('the dialog applies its conditions and closes', async () => {
  const { sent, onclose } = await setup(MatchingDialog as never)
  await screen.getByRole('textbox', { name: 'Condition 1' }).fill('type:Enemy')
  await screen.getByRole('button', { name: 'MAPSEL_Select', exact: true }).click()
  await vi.waitFor(() =>
    expect(sent('map/selection/matching')).toEqual([{ view: 0, inputs: ['type:Enemy'], any: false }]),
  )
  await vi.waitFor(() => expect(onclose).toHaveBeenCalledOnce())
})

test('the axes of a grid are settings', async () => {
  const { sent, choose, project } = await setup(GridDialog as never)
  await choose('MAPSEL_Target_Grid', 'MAPSEL_Grid_Secondary')
  expect(choicesOf(project, 0).grid).toBe('Secondary')
  const position = screen.getByRole('group', { name: 'MAPSEL_Snap_Position' })
  await position.getByRole('checkbox', { name: 'Y' }).click()
  await vi.waitFor(() =>
    expect(sent('settings/set')).toEqual([
      { values: { MapEditor_Grids: { ...grids, Secondary: { ...axes, RootAxis: 0, SnapPosition_Y: true } } } },
    ]),
  )
  await screen.getByRole('button', { name: 'MAPSEL_To_This_Grid' }).click()
  await vi.waitFor(() => expect(sent('map/selection/adjust-to-grid')).toEqual([{ view: 0, grid: 'Secondary' }]))
  expect(nextGrid('Tertiary')).toBe('Primary')
})

test('a group is made, renamed and changed', async () => {
  const { page, sent, button, project } = await setup(Groups)
  await button('MAP_SelectionGroups_Create').click()
  await vi.waitFor(() => expect(sent('map/groups/create')).toEqual([{ view: 0 }]))
  await page.getByRole('textbox', { name: 'MAP_SelectionGroups_Name_Header' }).fill('Tents')
  await userEvent.keyboard('{Tab}')
  const of = { view: 0, group: 'guid' }
  await vi.waitFor(() => expect(sent('map/groups/rename')).toEqual([{ ...of, name: 'Tents' }]))
  await button('MAP_SelectionGroups_Remove_Selected').click()
  await vi.waitFor(() => expect(sent('map/groups/change-objects')).toEqual([{ ...of, add: false }]))
  await button('MAP_SelectionGroups_Hide').click()
  await vi.waitFor(() => expect(sent('map/groups/show')).toEqual([{ ...of, visible: false }]))
  await expect.element(page.getByRole('list', { name: 'Contents (2)' })).toHaveTextContent('c1000_9000c1000_9001')

  // Shift adds to the selection, and a double click selects and shows
  await page.getByRole('option', { name: /Gate/ }).click({ modifiers: ['Shift'] })
  await vi.waitFor(() => expect(sent('map/groups/select')).toEqual([{ ...of, add: true }]))
  expect(sharedOf(project).wanted[0]).toBeUndefined()
  await page.getByRole('option', { name: /Gate/ }).dblClick()
  await vi.waitFor(() => expect(sharedOf(project).wanted[0]).toEqual({ object: null }))
  expect(sent('map/groups/select').at(-1)).toEqual({ ...of, add: false })

  await button('MAP_SelectionGroups_Duplicate').click()
  await vi.waitFor(() =>
    expect(sent('map/object/duplicate')).toEqual([{ objects: [20, 21], map: null, node: null, group: true }]),
  )
})

test('a document change without a view event refreshes selection group rows', async () => {
  const { page, lists, mock, project } = await setup(Groups)
  const gate = page.getByRole('option', { name: /Gate/ })
  await expect.element(gate).toBeVisible()
  lists.rows['map/groups'] = [{ id: 0, cells: ['Camp', '2', 'guid'] }]
  mock.emit({ kind: 'doc-changed', project, cause: { kind: 'Replace' }, version: 2, docs: [lists.doc], ids: 'All' })
  await expect.element(gate).not.toBeInTheDocument()
  await expect.element(page.getByRole('option', { name: /Camp/ })).toBeVisible()
})

test('a group stays when its objects do', async () => {
  let question: string | null = '2 will break'
  const { sent, button } = await setup(Groups, {
    'map/object/broken-references': () => ({ references: [], question }),
    'map/selection/groups': () => ({
      map: 3,
      game: 7,
      name: 'm10',
      selected: [20],
      groups: [{ guid: group.id, name: group.name, objects: [20, 21], missing: [] }],
    }),
    'map/selection/group': () => null,
  })
  const both = button('MAP_SelectionGroups_Delete_Group_And_Objects')
  await both.click()
  await expect.element(screen.getByText('2 will break')).toBeVisible()
  await userEvent.keyboard('{Escape}')
  await expect.element(screen.getByText('2 will break')).not.toBeInTheDocument()
  expect(sent('map/object/delete')).toEqual([])
  expect(sent('map/groups/delete')).toEqual([])
  expect(sent('map/selection/group')).toEqual([])
  question = null
  await both.click()
  await vi.waitFor(() =>
    expect(sent('map/selection/group')).toEqual([
      { view: 0, map: 3, action: 'DeleteWithObjects', guid: 'guid', name: '', objects: [20, 21], clear: false },
    ]),
  )
  expect(sent('map/groups/delete')).toEqual([])
  expect(sent('map/object/delete')).toEqual([])
})

test('without a map there are no groups', async () => {
  const { page } = await setup(Groups, { 'map/groups/state': () => null })
  await expect.element(page.getByText('MAP_SelectionGroups_No_Map')).toBeVisible()
})

test('the menu has what fits the object', () => {
  const labels = (items: MenuItem[]): unknown[] =>
    items.map((one) =>
      one === '-' ? one : 'items' in one ? labels(one.items as MenuItem[]) : (one as { label: string }).label,
    )
  const call = () => Promise.reject(new ApiError({ code: 'Cancelled', message: '', details: null }))
  const act = selectionActions(
    { id: 1, call } as never,
    () => 0,
    () => {},
  )
  expect(labels(selectionItems(act, about)).slice(0, 2)).toEqual([
    ['MAPSEL_By_Matching', 'MAPSEL_By_Type', 'MAPSEL_By_ModelName'],
    'MAPSEL_Partner_Parts',
  ])
  const light = { count: 1, hasModel: false, hasLayer: true, partner: null }
  expect(labels(selectionItems(act, light)).slice(0, 2)).toEqual([
    ['MAPSEL_By_Matching', 'MAPSEL_By_Type', 'MAPSEL_By_Layer'],
    'MAP_SelectionGroups_Create_Context',
  ])
})
