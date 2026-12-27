import { expect, test } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type {
  MapInfoSpot,
  MapInfoState,
  MapInfoValue,
  WorldMapImage,
  WorldMapSourceInfo,
  WorldMapTile,
} from '../../../bindings/ed-maptools/world_map'
import Panel from '../Panel.test.svelte'
import { gridOf, inSight, onImage, toInfo, zoomed } from './geometry'
import { colorsOf } from './squares.svelte'
import WorldMap from './WorldMap.svelte'

setTexts({
  MAP_MapInfo_Selected: 'Selected: {0}',
  MAP_MapInfo_Status_Modified: '{0} unsaved',
  MAP_MapInfo_Value_None: '{0} None',
})

const SIZE = 10496
const image: WorldMapImage = {
  image: 'M00',
  size: SIZE,
  hasUnderground: false,
  levels: [
    { scale: 1, topRow: 40, cells: [] },
    { scale: 0.75, topRow: 30, cells: [] },
    { scale: 0.2, topRow: 8, cells: [[4, 4]] },
  ],
}
const sources: WorldMapSourceInfo[] = [
  { source: 'LandsBetween', title: 'LANDS', area: 'm60' },
  { source: 'ShadowOfTheErdtree', title: 'SHADOW', area: 'm61' },
]
const middle = SIZE / 2
const map = (name: string, kind: WorldMapTile['kind'], size: number, isOfSource = true): WorldMapTile => ({
  name,
  alias: `at ${name}`,
  kind,
  x: middle - size / 2,
  y: middle - size / 2,
  size,
  isOfSource,
})
const maps = [
  map('m60_12_00_02', 'Large', 1024),
  map('m60_48_00_00', 'Small', 256),
  map('m60_48_00_10', 'Small', 256, false),
]
const palette: MapInfoValue[] = [
  { id: 0, name: 'Rain', color: [40, 90, 220], fields: ['weatherLogId = 20'] },
  { id: 1, name: 'Clear', color: [200, 180, 60], fields: [] },
]
/** In the middle of the image, so that its pixels begin at 0. */
const info: MapInfoState = {
  isOpen: true,
  tiles: [
    {
      name: 'm60_00_00_02',
      column: 0,
      row: 0,
      x: middle,
      y: middle,
      size: 1024,
      stamp: 5,
      isUnsaved: true,
      hasErrors: false,
    },
  ],
  unsaved: 1,
  failed: 0,
  layers: [
    { layer: 'MapPiece', title: 'PIECE', param: 'MapPieceTexParam' },
    { layer: 'Weather', title: 'WEATHER', param: 'WeatherLotTexParam' },
  ],
  history: { editor: 'map', view: 4294967295 },
}
const spot: MapInfoSpot = {
  text: 'm60_00_00_02, pixel (1, 2)',
  layers: [
    { layer: 'MapPiece', value: 3, text: '3 Here' },
    { layer: 'Weather', value: 0, text: '0 Rain' },
  ],
}

const press = (id: string, key: number, text: string) => ({
  id,
  bindings: [{ key, code: null, ctrl: false, shift: false, alt: false, text }],
})
const keybinds = {
  keys: [],
  mouse: [
    press('MapEditor_Select_Map_In_World_Map', 2, 'Right'),
    press('MapEditor_World_Map_Drag_Start', 0, 'Left'),
    press('MapEditor_Map_Information_Paint', 0, 'Left'),
    press('MapEditor_Map_Information_Pick', 2, 'Right'),
    press('MapEditor_Map_Information_Pan', 1, 'Middle'),
  ],
}

let project = 2300
async function setup(more: MockHandlers = {}) {
  await screen.viewport(900, 1200)
  const pixels = new Uint8Array(8 + 256 * 256 * 4).fill(200)
  new DataView(pixels.buffer).setUint32(0, 256, true)
  new DataView(pixels.buffer).setUint32(4, 256, true)
  const mock = mockBackend({
    'settings/get': () => ({
      WorldMapDisplayTiles: true,
      WorldMapDisplaySmallTiles: true,
      WorldMapDisplayMediumTiles: true,
      WorldMapDisplayLargeTiles: true,
      WorldMapFilter_RestrictBySource: true,
      MapInfo_BrushSize: 8,
      MapInfo_Opacity: 0.5,
    }),
    'settings/set': () => null,
    'settings/keybinds': () => keybinds as never,
    'map/world-map/sources': () => sources,
    'map/world-map/image': () => image,
    'map/world-map/picture': () => pixels.buffer,
    'map/world-map/tiles': () => maps,
    'map/maps': () => [],
    'map/load-all': () => null,
    'map/map-info/state': () => info,
    'map/map-info/palette': () => palette,
    'map/map-info/find': () => [1],
    'map/map-info/pixels': () => new Uint8Array(65536).buffer,
    'map/map-info/at': () => spot,
    'map/map-info/paint': () => null,
    'map/map-info/fill': () => null,
    'map/map-info/reload': () => null,
    'edit/steps': () => ({ version: 1, refused: null, undo: [{ id: 1, name: 'a' }], redo: [] }) as never,
    'edit/undo': () => null as never,
    ...more,
  })
  render(Panel, { of: WorldMap, project: project++ })
  const canvas = screen.getByRole('application')
  await expect.element(canvas).toBeVisible()
  const element = canvas.element() as HTMLElement
  // The image was put in the middle of this. It stays there when the other mode takes more of the width
  const { width } = element.getBoundingClientRect()
  const send = (type: string, x: number, y: number, button = 0, buttons = 0) => {
    const box = element.getBoundingClientRect()
    const place = { clientX: box.left + width / 2 + x, clientY: box.top + box.height / 2 + y }
    const more = { bubbles: true, cancelable: true, isPrimary: true, pointerId: 1 }
    element.dispatchEvent(new PointerEvent(type, { ...place, ...more, button, buttons }))
  }
  element.setPointerCapture = () => {}
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { mock, send, sent }
}

const infoMode = async () => {
  await screen.getByRole('button', { name: 'MAPWLD_Options' }).click()
  await screen.getByRole('menuitem', { name: 'MAP_MapInfo_Mode', exact: true }).hover()
  await screen.getByRole('menuitemcheckbox', { name: 'MAP_MapInfo_Mode_Editor' }).click()
  await expect.element(screen.getByRole('radio', { name: 'WEATHER' })).toBeChecked()
}

test('maps under the pointer are named, picked and loaded', async () => {
  const { send, sent } = await setup()
  await expect.poll(() => sent('map/world-map/picture')).toEqual([{ image: 'M00', level: 2, x: 4, y: 4 }])
  await expect.poll(() => sent('settings/keybinds').length).toBeGreaterThan(0)
  await expect
    .poll(() => {
      send('pointermove', 0, 0)
      return screen.getByRole('tooltip').query()?.textContent
    })
    .toContain('m60_48_00_00')
  // Of another variant
  expect(screen.getByRole('tooltip').element().textContent).not.toContain('m60_48_00_10')
  send('pointerdown', 0, 0, 2, 2)
  await screen.getByRole('button', { name: 'MAP_MapInfo_Selected_Tiles_Load m60_48_00_00' }).click()
  await expect
    .poll(() => sent('map/load-all'))
    .toEqual([{ view: 0, maps: ['m60_48_00_00'], preferred: 'm60_48_00_00' }])
  // The small one is first
  const names = screen.getByRole('button', { name: /_Load m60/ }).elements()
  expect(names.map((button) => button.getAttribute('aria-label')?.split(' ')[1])).toEqual([
    'm60_48_00_00',
    'm60_12_00_02',
  ])

  // The image follows the pointer, and then something else is under it
  send('pointerdown', 0, 0, 0, 1)
  send('pointermove', 90, 0, 0, 1)
  send('pointerup', 90, 0)
  await expect.element(screen.getByRole('tooltip')).toBeVisible()
  send('pointermove', 0, 0)
  await expect.element(screen.getByRole('tooltip')).not.toBeInTheDocument()
})

test('map information is painted, filled, picked and undone', async () => {
  const { send, sent } = await setup()
  await infoMode()
  await expect.poll(() => sent('map/map-info/pixels')).toEqual([{ stamp: 5, layer: 'Weather' }])
  await screen.getByRole('option', { name: '1 Clear' }).click()

  // One pixel of the page is 12.5 of the image and 3.1 of the map information
  const pixel = 1 / (840 / SIZE) / 4
  send('pointermove', 10, 10)
  await expect.element(screen.getByText('WEATHER: 0 Rain')).toBeVisible()
  send('pointerdown', 10, 10, 0, 1)
  send('pointermove', 20, 10, 0, 1)
  send('pointerup', 20, 10)
  await expect.poll(() => sent('map/map-info/paint').length).toBe(1)
  const stroke = sent('map/map-info/paint')[0] as { points: [number, number][] }
  expect(stroke).toMatchObject({ area: 'm60', layer: 'Weather', size: 8, value: 1 })
  expect(stroke.points.map((point) => point.map(Math.round))).toEqual([
    [Math.round(10 * pixel), Math.round(10 * pixel)],
    [Math.round(20 * pixel), Math.round(10 * pixel)],
  ])

  send('pointerdown', 10, 10, 2, 2)
  await expect.element(screen.getByText('Selected: 0 Rain')).toBeVisible()
  await expect.element(screen.getByText('weatherLogId = 20')).toBeVisible()
  await screen.getByRole('radio', { name: 'MAP_MapInfo_Tool_Fill' }).click()
  send('pointerdown', 10, 10, 0, 1)
  const place = Math.floor(10 * pixel)
  await expect
    .poll(() => sent('map/map-info/fill'))
    .toEqual([{ area: 'm60', layer: 'Weather', value: 0, x: place, y: place }])

  await screen.getByRole('button', { name: 'MAP_MapInfo_Undo' }).click()
  await expect.poll(() => sent('edit/undo')).toEqual([info.history])
  await expect.element(screen.getByRole('button', { name: 'MAP_MapInfo_Redo' })).toBeDisabled()

  // Another layer has other values
  await screen.getByRole('radio', { name: 'PIECE' }).click()
  await expect.element(screen.getByText('Selected: 255 None')).toBeVisible()
})

test('values are searched, and reading again asks when something is unsaved', async () => {
  const { sent } = await setup()
  await infoMode()
  await expect.element(screen.getByText('1 unsaved')).toBeVisible()
  await userEvent.fill(screen.getByRole('textbox', { name: 'MAPWLD_Search_Values' }), 'clear')
  await expect.element(screen.getByRole('option', { name: '0 Rain' })).not.toBeInTheDocument()
  await expect.element(screen.getByRole('option', { name: '1 Clear' })).toBeVisible()
  await screen.getByRole('button', { name: 'MAP_MapInfo_Reload' }).click()
  expect(sent('map/map-info/reload')).toEqual([])
  await screen.getByRole('dialog').getByRole('button', { name: 'MAP_MapInfo_Reload' }).click()
  await expect.poll(() => sent('map/map-info/reload').length).toBe(1)
})

test('files are read once', async () => {
  let isOpen = false
  const { sent } = await setup({
    'map/map-info/state': () => (isOpen ? info : { ...info, isOpen, tiles: [] }),
    'map/map-info/open': () => {
      isOpen = true
      return null
    },
  })
  await infoMode()
  expect(sent('map/map-info/open').length).toBe(1)
})

test('another game says why there is nothing', async () => {
  await screen.viewport(900, 1200)
  mockBackend({
    'settings/get': () => ({}),
    'settings/keybinds': () => keybinds as never,
    'map/world-map/sources': () => [],
  })
  render(Panel, { of: WorldMap, project: project++ })
  await expect.element(screen.getByText('MAPWLD_Unsupported')).toBeVisible()
})

test('places on the page, the image and the map information', () => {
  const camera = { x: 10, y: 20, zoom: 0.5 }
  const next = zoomed(camera, 3, [100, 100])
  expect(onImage(next, [100, 100]).map(Math.round)).toEqual([180, 160])
  expect(zoomed(camera, 100, [0, 0]).zoom).toBe(10)
  const box = { width: 300, height: 300 }
  expect(inSight({ x: 1000, y: -1000, zoom: 0.5 }, 1000, box)).toEqual({ x: 236, y: -436, zoom: 0.5 })
  const grid = gridOf({ x: 1024, y: 5376, size: 1024, column: 8, row: 10 })
  // The upper left corner of the tile
  expect(toInfo(grid, [1024, 5376])).toEqual([2048, -2560])
})

test('values have the colours of their rows', () => {
  const bytes = (colors: Uint32Array, id: number) => [...new Uint8Array(colors.buffer, id * 4, 4)]
  const all = colorsOf(palette, { opacity: 0.5, selected: undefined, none: 255 })
  expect([bytes(all, 0), bytes(all, 7), bytes(all, 255)[3]]).toEqual([[40, 90, 220, 127], [255, 0, 255, 127], 0])
  const one = colorsOf(palette, { opacity: 0.5, selected: 1, none: 255 })
  expect([bytes(one, 0)[3], bytes(one, 1)[3], bytes(one, 255)[3]]).toEqual([25, 127, 0])
  expect(bytes(colorsOf(palette, { opacity: 1, selected: 255, none: 255 }), 255)).toEqual([255, 255, 255, 255])
})
