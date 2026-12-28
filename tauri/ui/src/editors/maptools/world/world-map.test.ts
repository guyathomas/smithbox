import { tick } from 'svelte'
import { expect, test } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { connected } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { Block, Info, Palette } from '../../../bindings/ed-maptools/world'
import Panel from '../../map/Panel.test.svelte'
import World from './World.svelte'
import { stateOf } from './state.svelte'

setTexts({
  MAP_MapInfo_Status_Modified: '{0} unsaved',
  MAP_MapInfo_Mode_Editor: 'Edit information',
  MAP_MapInfo_Selected_Tiles_Load: 'Load',
  MAP_MapInfo_Layer_Weather: 'Weather',
  MAP_MapInfo_Layer_MapPiece: 'Map piece',
  MAP_MapInfo_Value_None: '{0} None',
  MAP_MapInfo_Undo: 'Undo',
  MAP_MapInfo_Redo: 'Redo',
  MAP_MapInfo_Tool_Fill: 'Fill',
  MAP_World_Locate: 'Zoom to tile',
  MAPWLD_Reload_All: 'Reload all',
})

const revision = { first: 4, version: 2 }
const info: Info = {
  revision,
  undo: true,
  redo: false,
  tiles: [{ name: 'm60_08_10_02', doc: 4, version: 5, area: 60, x: 8, y: 10, dirty: true, errors: [null, null] }],
  errors: [],
}
const size = 10496
const block = (name: string, level: number, width: number): Block => ({
  name,
  alias: 'at ' + name,
  level,
  area: 60,
  variant: 0,
  x: (size - width) / 2,
  y: (size - width) / 2,
  size: width,
})
const palette: Palette = {
  param: 'WeatherLotTexParam',
  entries: [
    { id: 0, name: 'Rain', color: [40, 90, 220], fields: ['weatherLogId = 20'] },
    { id: 1, name: 'Clear', color: [200, 180, 60], fields: [] },
  ],
}
let project = 2300
const button = (name: string) => screen.getByRole('button', { name, exact: true })
async function setup(more: MockHandlers = {}) {
  await screen.viewport(950, 1100)
  const pixels = new Uint8Array(8 + 256 * 256 * 4).fill(200)
  new DataView(pixels.buffer).setUint32(0, 256, true)
  new DataView(pixels.buffer).setUint32(4, 256, true)
  const mock = mockBackend({
    'settings/get': () => ({
      WorldMapDisplayTiles: true,
      WorldMapDisplaySmallTiles: true,
      WorldMapDisplayLargeTiles: true,
      WorldMapFilter_RestrictBySource: true,
      MapInfo_BrushSize: 8,
      MapInfo_Opacity: 0.5,
    }),
    'settings/set': () => null,
    'settings/keybinds': () => ({ mouse: [] }) as never,
    'map/world/game': () => 'ER',
    'map/world/open': () => ({ size, scales: [1, 0.75, 0.2], cells: [{ map: 'M00', level: 2, x: 4, y: 4 }] }),
    'map/world/image': () => pixels.buffer,
    'map/world/blocks': () => [block('m60_12_00_02', 2, 1024), block('m60_48_00_00', 0, 256)],
    'map/maps': () => [],
    'map/load': () => null,
    'map/load-all': () => null,
    'map/world/load': () => null,
    'map/world/info': () => info,
    'map/world/palette': () => palette,
    'map/world/find': () => [1],
    'map/world/plane': () => new Uint8Array(65536).buffer,
    'map/world/at': () => [{ layer: 'Weather', value: 0, name: 'Rain' }],
    'map/world/paint': () => 1,
    'map/world/reload': () => null,
    'map/world/history': () => null,
    ...more,
  })
  const id = project++
  render(Panel, { of: World, project: id })
  const canvas = screen.getByLabelText('MAP_MapInfo_Window_Title')
  await expect.element(canvas).toBeVisible()
  const element = canvas.element() as HTMLElement
  const send = (type: string, x: number, y: number, button = 0, buttons = 0) => {
    const box = element.getBoundingClientRect()
    const place = { clientX: box.left + box.width / 2 + x, clientY: box.top + box.height / 2 + y }
    element.dispatchEvent(
      new PointerEvent(type, {
        ...place,
        bubbles: true,
        cancelable: true,
        isPrimary: true,
        pointerId: 1,
        button,
        buttons,
      }),
    )
  }
  element.setPointerCapture = () => {}
  const sent = (name: string) => mock.calls.filter((c) => c.name === name).map((c) => c.args)
  const wheel = (deltaY: number) => {
    const box = element.getBoundingClientRect()
    element.dispatchEvent(
      new WheelEvent('wheel', {
        deltaX: 12,
        deltaY,
        bubbles: true,
        cancelable: true,
        clientX: box.left + box.width / 2,
        clientY: box.top + box.height / 2,
      }),
    )
  }
  return { send, sent, wheel, state: stateOf(id, 0) }
}

test('maps under the pointer have aliases, can be picked and loaded, and empty space preserves the selection', async () => {
  const { send, sent } = await setup()
  await expect.poll(() => sent('map/world/image').length).toBe(1)
  send('pointermove', 0, 0)
  await expect.poll(() => screen.getByRole('tooltip').element().textContent).toContain('at m60_48_00_00')
  send('pointerdown', 0, 0, 2, 2)
  await expect.element(button('MAP_World_LoadSelected')).toBeVisible()
  await button('Load').first().click()
  await expect.poll(() => sent('map/load')).toEqual([{ view: 0, map: 'm60_48_00_00', select: true, atOnce: false }])
  send('pointerdown', 80, 0, 2, 2)
  await button('MAP_World_LoadSelected').click()
  await expect.poll(() => sent('map/load-all')).toMatchObject([{ maps: ['m60_48_00_00', 'm60_12_00_02'] }])
  send('pointerdown', 0, 0, 0, 1)
  send('pointermove', 90, 0, 0, 1)
  send('pointerup', 90, 0)
  send('pointermove', 0, 0)
  await expect.poll(() => screen.getByRole('tooltip').element().textContent).not.toContain('m60_')
})

test('horizontal scrolling leaves the camera alone and one wheel step zooms from the initial scale', async () => {
  const { wheel, state } = await setup()
  wheel(0)
  await tick()
  expect(state.zoom).toBe(0)
  wheel(-100)
  await expect.poll(() => state.zoom).toBeCloseTo((840 / size) * 1.15)
  wheel(100)
  await expect.poll(() => state.zoom).toBeCloseTo(840 / size)
})

test('a stroke crosses the panel in one edit, and picking, filling and undo use the active revision', async () => {
  const { send, sent } = await setup()
  await button('Edit information').click()
  await button('Zoom to tile').click()
  await expect.poll(() => sent('map/world/plane')).toEqual([{ doc: 4, version: 5, layer: 'Weather' }])
  await button('1 Clear').click()
  send('pointermove', 0, 0)
  await expect.poll(() => screen.getByRole('tooltip').element().textContent).toMatch(/Weather\s+0\s+Rain/)
  const reads = sent('map/world/at').length
  send('pointermove', 0, 0)
  await tick()
  expect(sent('map/world/at')).toHaveLength(reads)
  send('pointerdown', 0, 0, 0, 1)
  send('pointermove', 10, 0, 0, 1)
  send('pointerup', 10, 0)
  await expect.poll(() => sent('map/world/paint').length).toBe(1)
  const stroke = sent('map/world/paint')[0] as { tool: { Brush: { points: number[][] } } }
  expect(stroke).toMatchObject({ revision, area: 60, layer: 'Weather', value: 1, tool: { Brush: { size: 8 } } })
  expect(stroke.tool.Brush.points).toHaveLength(2)
  expect(stroke.tool.Brush.points[0]!.map(Math.round)).toEqual([2176, -2432])
  await expect.element(button('Undo')).toBeEnabled()
  send('pointerdown', 0, 0, 2, 2)
  await expect.element(screen.getByRole('textbox', { name: 'MAP_MapInfo_Value_Header' })).toHaveValue('0')
  await expect.element(screen.getByText('weatherLogId = 20')).toBeVisible()
  await button('Fill').click()
  send('pointerdown', 0, 0, 0, 1)
  await expect
    .poll(() => sent('map/world/paint').at(-1))
    .toMatchObject({ revision, layer: 'Weather', value: 0, tool: { Fill: {} } })
  await button('Undo').click()
  await expect.poll(() => sent('map/world/history')).toEqual([{ revision, redo: false }])
  await expect.element(button('Redo')).toBeDisabled()
})

test('a new layer starts with no paint value and uses that layer for the next stroke', async () => {
  const { send, sent } = await setup({
    'map/world/palette': ({ layer }) =>
      layer === 'Weather'
        ? palette
        : { param: 'MapPiece', entries: [{ id: 5, name: 'Hill', color: [10, 20, 30], fields: [] }] },
  })
  await button('Edit information').click()
  await button('Zoom to tile').click()
  await button('1 Clear').click()
  const value = screen.getByRole('textbox', { name: 'MAP_MapInfo_Value_Header' })
  await expect.element(value).toHaveValue('1')
  await screen.getByRole('combobox', { name: /^MAP_MapInfo_Layer_Header/ }).click()
  await screen.getByRole('option', { name: 'Map piece' }).click()
  await expect.element(button('5 Hill')).toBeVisible()
  await expect.element(button('1 Clear')).not.toBeInTheDocument()
  await expect.element(value).toHaveValue('255')
  await button('5 Hill').click()
  await expect.poll(() => sent('map/world/plane').at(-1)).toMatchObject({ layer: 'MapPiece' })
  send('pointerdown', 0, 0, 0, 1)
  send('pointerup', 0, 0)
  await expect.poll(() => sent('map/world/paint')).toMatchObject([{ revision, layer: 'MapPiece', value: 5 }])
})

test('Nightreign excludes other variants under the pointer when restricted to this map source', async () => {
  const variant = (name: string, id: number) => ({ ...block(name, 0, 256), variant: id })
  const { send, sent } = await setup({
    'map/world/game': () => 'NR',
    'map/world/blocks': () => [variant('m60_48_00_10', 1), variant('m60_48_00_00', 0)],
  })
  await expect.poll(() => sent('settings/keybinds').length).toBeGreaterThan(0)
  await expect.poll(() => sent('map/world/image').length).toBeGreaterThan(0)
  send('pointermove', 0, 0)
  const tip = screen.getByRole('tooltip')
  await expect.poll(() => tip.element().textContent).toContain('m60_48_00_00')
  expect(tip.element().textContent).not.toContain('m60_48_00_10')
  send('pointerdown', 0, 0, 2, 2)
  await button('Load').click()
  await expect.poll(() => sent('map/load')).toMatchObject([{ view: 0, map: 'm60_48_00_00' }])
})

test('palette search filters the rows and reloading asks first', async () => {
  const { sent } = await setup()
  await button('Edit information').click()
  await expect.element(screen.getByText('1 unsaved')).toBeVisible()
  await userEvent.fill(screen.getByRole('textbox', { name: 'MAP_World_FilterRows' }), 'clear')
  await expect.poll(() => sent('map/world/find')).toMatchObject([{ area: 60, layer: 'Weather', search: 'clear' }])
  await expect.element(button('0 Rain')).not.toBeInTheDocument()
  await expect.element(button('1 Clear')).toBeVisible()
  await button('Reload all').click()
  expect(sent('map/world/reload')).toEqual([])
  await screen.getByRole('dialog').getByRole('button', { name: 'Reload all' }).click()
  await expect.poll(() => sent('map/world/reload')).toEqual([revision])
})

test('map information is read once when the editor opens', async () => {
  const { sent } = await setup()
  expect(sent('map/world/load')).toEqual([])
  await button('Edit information').click()
  await expect.element(button('1 Clear')).toBeVisible()
  expect(sent('map/world/load')).toHaveLength(1)
})

test('another game says why there is no map', async () => {
  const mock = mockBackend({ 'map/world/game': () => null })
  render(Panel, { of: World, project: project++ })
  await expect.element(screen.getByText('MAP_MapInfo_Not_Supported')).toBeVisible()
  expect(mock.calls.some((c) => c.name === 'map/world/open')).toBe(false)
})

test('the camera and editing choices belong to one view and are cleared on close', async () => {
  const mock = mockBackend()
  await connected()
  const id = project++
  const first = stateOf(id, 0)
  first.zoom = 3
  first.pan = [45, 200]
  first.selected = ['m60_12_00_02']
  first.editing = true
  const other = stateOf(id, 1)
  expect(stateOf(id, 0)).toBe(first)
  expect(other).toMatchObject({ zoom: 0, editing: false, pan: [0, 0], selected: [] })
  expect(stateOf(project++, 0)).not.toBe(first)
  mock.emit({ kind: 'view-changed', project: id, editor: 'map', view: 0, change: 'Closed' })
  expect(stateOf(id, 0)).not.toBe(first)
  expect(stateOf(id, 1)).toBe(other)
  mock.emit({ kind: 'projects-changed', open: [], selected: null })
  expect(stateOf(id, 1)).not.toBe(other)
})

test('Nightreign keeps its own map grid when only surface maps are available and menu images are missing', async () => {
  const { send, sent } = await setup({
    'map/world/game': () => 'NR',
    'map/world/blocks': () => [{ ...block('m60_44_38_00', 0, 256), x: 640, y: 640 }],
    'map/world/open': () => {
      throw new Error('Missing images')
    },
  })
  await expect.element(screen.getByText('MAP_World_Unavailable')).toBeVisible()
  await expect.element(button('Edit information')).not.toBeInTheDocument()
  send('pointermove', 0, 0)
  await expect.poll(() => screen.getByRole('tooltip').element().textContent).toContain('m60_44_38_00')
  expect(sent('map/world/load')).toEqual([])
})
