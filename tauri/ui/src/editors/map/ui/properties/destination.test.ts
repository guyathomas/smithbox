import { expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeProps } from '$lib/props/testing'
import { openPanel } from '$lib/shell'
import type { Destination, Details, MapProperties, Stamp } from '../../../../bindings/ed-map/properties'
import Panel from '../../Panel.test.svelte'
import Properties from '../Properties.svelte'
import '../panels'

vi.mock('$lib/shell', async (original) => ({
  ...(await original<typeof import('$lib/shell')>()),
  openPanel: vi.fn(),
}))

setTexts({
  MAP_ConnectCollision_Load_Target: 'Load {0}',
  MAP_ConnectCollision_Target: 'Target {0}',
  MAP_ConnectCollision_Target_Missing: 'Missing {0}',
  MAP_Properties_Go_To_Map: 'Go to {0}',
})

const name = 'm11_00_00_00'
const stamp: Stamp = { view: 0, instance: 2, object: 20, source: [7, 1], target: null }
const button = (label: string) => page.getByRole('button', { name: label, exact: true })
let project = 17800

function setup(exists: boolean, loaded: number | null, collision = false) {
  const destination: Destination = { name, alias: 'City', exists, loaded }
  const role = collision ? 'ConnectCollision' : 'Connection'
  const summary: MapProperties = {
    search: '',
    exact: false,
    objects: [20],
    mixed: false,
    docs: [7],
    map: 7,
    mapName: 'm10_00_00_00',
    mapAlias: 'Castle',
    first: {
      id: 20,
      kind: collision ? 'Part' : 'Region',
      typeName: role,
      role,
      name: 'exit',
      shownName: 'exit',
      alias: '',
      parent: 90,
    },
    entry: true,
    canAddAtlas: false,
    rename: null,
    community: '',
    shape: null,
    shapes: [],
  }
  const details: Details = {
    stamp: { ...stamp, target: loaded === null ? null : [8, 3] },
    jump: null,
    collision: null,
    bases: [],
    destination: collision ? null : destination,
    connection: collision
      ? {
          destination,
          collisionName: 'h1',
          collision: 21,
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
        }
      : null,
  }
  const mock = mockBackend({
    ...fakeProps({ 20: [] }).handlers,
    'map/properties/info': () => summary,
    'map/properties/related': () => details,
    'map/properties/connection': () => null,
    'settings/get': () => ({ MapEditor_Properties_Display_Behavior_Information: true }),
    'project/navigate': () => null,
  })
  render(Panel, { of: Properties, project: ++project })
  return (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
}

test('a missing region destination offers no load or navigation action', async () => {
  setup(false, null)
  await expect.element(page.getByText('Missing ' + name)).toBeVisible()
  await expect.element(button('Load ' + name)).not.toBeInTheDocument()
  await expect.element(button('Go to ' + name)).not.toBeInTheDocument()
})

test('a closed region destination loads with the selected object and map revision', async () => {
  const sent = setup(true, null)
  await button('Load ' + name).click()
  await vi.waitFor(() => expect(sent('map/properties/connection')).toEqual([{ stamp, change: { kind: 'Load' } }]))
  expect(sent('project/navigate')).toEqual([])
})

test.each([false, true])('Go to Map selects the root in its owning view (collision %s)', async (collision) => {
  const sent = setup(true, 3, collision)
  await button('Go to ' + name).click()
  await vi.waitFor(() => expect(sent('project/navigate')).toEqual(['map/select/' + name]))
  expect(openPanel).toHaveBeenCalledWith('map/contents', { view: 3 })
  expect(sent('map/properties/connection')).toEqual([])
  await expect.element(button('MAP_ConnectCollision_View_From_Here')).not.toBeInTheDocument()
})

test('same-view connections keep the View From Here action alongside Go to Map', async () => {
  setup(true, 0, true)
  await expect.element(button('Go to ' + name)).toBeVisible()
  await expect.element(button('MAP_ConnectCollision_View_From_Here')).toBeVisible()
})
