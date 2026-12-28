import { afterEach, beforeEach, expect, test } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { projectApi } from '$lib/api'
import type { MockHandlers } from '$lib/api/mock'
import { setTexts, startKit } from '$lib/kit'
import { newSettings, texts } from '$lib/settings/testing'
import { startShell } from '$lib/shell'
import { fakeProgram, type FakeProgram } from '$lib/shell/testing'
import type { LightValues, ViewLight } from '../../../../bindings/ed-map/rendering'
import type { ViewportInfo, ViewportLook } from '../../../../bindings/sb-render/viewport_ui'
import type { Settings } from '../../../../bindings/sb-settings/settings'
import { RenderingTool } from '..'

const nothing: ViewLight = {
  maps: [],
  gparams: null,
  drawParams: null,
  volumes: null,
  borrowed: null,
  times: [],
  canFollowTime: false,
  lightmaps: null,
  modelSet: 1,
  values: [],
}
const values: LightValues = {
  map: 'm10_00_00_00',
  file: 'm10_00_0000',
  lights: [{ name: 'Sun', scene: '(1, 1, 1) x 2', models: '(1, 1, 1) x 3', source: 'mapbase' }],
  effects: [{ name: 'Bloom', value: 'Off', source: null }],
  notes: ['A note'],
}

let program: FakeProgram
let settings: Settings
let info: ViewportInfo
let look: ViewportLook
let light: ViewLight
let stops: (() => void)[] = []

beforeEach(async () => {
  await page.viewport(700, 1400)
  settings = newSettings()
  settings.Viewport_Rendering_Show_Status = false
  settings.Viewport_Rendering_Show_Resolved_Values = false
  settings.Viewport_Rendering_Show_Debug = false
  info = { editor: 'map', hasGrids: true, lightVolumes: true, mapLighting: true, mapLightsOnly: false }
  look = {
    isLitByMap: false,
    toneMap: 'Filmic',
    whitePoint: 2,
    shadowEnds: [10, 42.25],
    effects: ['Bloom', 'FXAA'],
    exposure: { mean: -1.234, now: 0.5, target: -0.25 },
    rain: null,
    volumes: 3,
    volumeExposure: 0.5,
    lights: 7,
  }
  light = structuredClone(nothing)
  const more: MockHandlers = {
    'settings/get': ({ keys }) =>
      (keys
        ? Object.fromEntries(keys.map((key) => [key, settings[key as keyof Settings]]))
        : settings) as Partial<Settings>,
    'settings/set': ({ values }) => {
      Object.assign(settings, values)
      program.mock.emit({ kind: 'settings-changed', keys: Object.keys(values) })
      return null
    },
    'viewport/info': () => info,
    'viewport/look': () => look,
    'map/rendering/light': () => light,
  }
  program = fakeProgram(more)
  const kit = await startKit()
  setTexts(texts)
  stops = [kit.stop, await startShell()]
})

afterEach(() => {
  // A key instead of a text is one that nobody has written
  const keys = document.body.innerHTML.match(/\b(VIEWPORT|REND|PREF|KIT)_\w+/g)
  stops
    .splice(0)
    .reverse()
    .forEach((stop) => stop())
  expect(keys).toBeNull()
})

const calls = (name: string) => program.mock.calls.filter((call) => call.name === name).map((call) => call.args)
const changes = () => calls('settings/set').map((args) => (args as { values: unknown }).values)
const text = (key: string) => texts[`VIEWPORT_${key}`]!
const button = (key: string) => page.getByRole('button', { name: text(key), exact: true })
const check = (key: string) => page.getByRole('checkbox', { name: text(key), exact: true })
const list = (key: string) => page.getByRole('combobox', { name: new RegExp(`^${text(key)}: `) })
const field = (key: string) => page.getByRole('textbox', { name: text(key), exact: true })
const said = (what: string | RegExp) => page.getByText(what)

async function show(view: number | null = 0, viewport: number | undefined = 1) {
  await render(RenderingTool, { viewport, api: projectApi(1), view })
}
async function open(key: string) {
  await page.getByText(text(key), { exact: true }).first().click()
}
async function pick(key: string, choice: string) {
  await list(key).click()
  await page.getByRole('option', { name: choice, exact: true }).click()
}

test('without a viewport there is nothing to set', async () => {
  await render(RenderingTool, { viewport: undefined, api: projectApi(1), view: 0 })
  await expect.element(said(text('Rendering_Tool_No_Viewport'))).toBeVisible()
  expect(calls('viewport/info')).toEqual([])
  expect(calls('viewport/look')).toEqual([])
  expect(calls('map/rendering/light')).toEqual([])
})

test('sections are there for what the viewport has', async () => {
  await show()
  await expect.element(said(text('Rendering_Tab_Shadows'))).toBeVisible()
  await expect.element(said(text('Rendering_Tab_BTL_Lights'))).toBeVisible()
  expect(said(text('Menubar_Header_Map_Lighting')).elements()).toHaveLength(0)
  expect(said(text('Menubar_Header_Global_Illumination')).elements()).toHaveLength(0)
  expect(calls('map/rendering/light')[0]).toEqual({ view: 0, withValues: false })
})

test('the file, the weather and the time that light the maps', async () => {
  light = {
    ...nothing,
    maps: ['m10_00_00_00'],
    gparams: {
      files: ['m10_00_0000', 'm10_00_0100'],
      others: ['m11_00_0000'],
      weathers: [
        { number: 2, name: 'Rain' },
        { number: 5, name: null },
      ],
      ofCollision: 'm10_00_0100',
    },
    times: [
      { hours: 0, name: 'Midnight' },
      { hours: 12, name: 'Noon' },
    ],
    canFollowTime: true,
    values: [values],
  }
  await show()
  await open('Menubar_Header_Map_Lighting')
  await pick('Menubar_Map_Lighting_File', 'm10_00_0000')
  await button('Menubar_Map_Lighting_From_Collision').click()
  await expect.element(check('Menubar_Map_Lighting_Weather_Outdoor')).toBeDisabled()
  await pick('Menubar_Map_Lighting_Weather', '02: Rain')
  await expect.element(check('Menubar_Map_Lighting_Weather_Outdoor')).toBeEnabled()
  await page.getByRole('button', { name: 'Noon', exact: true }).click()
  expect(changes()).toEqual([
    { Viewport_Map_Lighting_File: 'm10_00_0000' },
    { Viewport_Map_Lighting_File: 'm10_00_0100' },
    { Viewport_Map_Lighting_Weather: 2 },
    { Viewport_Map_Lighting_Hours: 12 },
  ])

  // The tables are hidden until they are asked for, and only then the files are read
  expect(page.getByRole('table').elements()).toHaveLength(0)
  settings.Viewport_Rendering_Show_Resolved_Values = true
  program.mock.emit({ kind: 'settings-changed', keys: [] })
  await expect.element(page.getByRole('cell', { name: '(1, 1, 1) x 3' })).toBeVisible()
  expect(calls('map/rendering/light').at(-1)).toEqual({ view: 0, withValues: true })
})

test('the rows that light the maps of Demon’s Souls', async () => {
  const bank = (name: string, usual: number) => ({
    name,
    param: `m02_${name}`,
    usual,
    rows: [{ id: usual, name: 'Day' }],
  })
  light = {
    ...nothing,
    drawParams: {
      map: 'm02_00_00_00',
      banks: [
        {
          ...bank('LightBank', 1),
          rows: [
            { id: 1, name: 'Day' },
            { id: 5, name: '' },
          ],
        },
        bank('ToneMapBank', 0),
        bank('ShadowBank', 0),
        bank('ToneCorrectBank', 0),
        { ...bank('FogBank', 0), rows: null },
      ],
      selected: { name: 'm0000', rows: [5, 4, 3, 2, 1] },
      litParts: 2,
      lights: 1,
    },
  }
  await show()
  await open('Menubar_Header_Map_Lighting')
  await expect.element(said(/m02_FogBank/)).toBeVisible()
  await pick('Rendering_DrawParam_LightBank_Row', '5')
  await button('Rendering_DrawParam_From_Part').click()
  await button('Rendering_DrawParam_Most_Used_All').click()
  const rows = (light: number, tone: number, shadow: number, correct: number, fog: number) => ({
    Viewport_Map_DrawParam_Light_Row: light,
    Viewport_Map_DrawParam_ToneMap_Row: tone,
    Viewport_Map_DrawParam_Shadow_Row: shadow,
    Viewport_Map_DrawParam_ToneCorrect_Row: correct,
    Viewport_Map_DrawParam_Fog_Row: fog,
  })
  expect(changes()).toEqual([{ Viewport_Map_DrawParam_Light_Row: 5 }, rows(5, 4, 3, 2, 1), rows(-1, -1, -1, -1, -1)])
})

test('another editor chooses the map and the volume that it borrows', async () => {
  light = {
    ...nothing,
    maps: ['m10_00_00_00'],
    gparams: { files: [], others: ['m11_00_0000'], weathers: [], ofCollision: null },
    volumes: { follows: null, maps: [], unlinked: 0, skipped: 0 },
    borrowed: {
      map: 'm10_00_00_00',
      defaultMap: 'm10_00_00_00',
      maps: ['m10_00_00_00', 'm11_00_00_00'],
      volumes: [{ id: 4, bakes: 2, light: 1.5 }],
      usual: 4,
      volume: 4,
      bake: 0,
    },
  }
  settings.Viewport_Rendering_Show_Status = true
  await show(null)
  await open('Menubar_Header_Global_Illumination')
  await expect.element(said(/Lit by m10_00_00_00 volume 4, bake 0/)).toBeVisible()
  expect(said(text('Rendering_Tab_BTL_Lights')).elements()).toHaveLength(0)
  await pick('Rendering_Environment_Volume', '0004: 2 bakes, light 1.5')
  await pick('Rendering_Environment_Map', 'm11_00_00_00')
  await open('Menubar_Header_Global_Illumination')
  await open('Menubar_Header_Map_Lighting')
  await list('Menubar_Map_Lighting_File').click()
  await page.getByRole('option', { name: /^m11_00_0000/ }).click()
  expect(changes()).toEqual([
    { Viewport_Environment_Volume: 4 },
    { Viewport_Environment_Map: 'm11_00_00_00', Viewport_Environment_Volume: -1 },
    { Viewport_Environment_Lighting_File: 'm11_00_0000' },
  ])
})

test('the state of the picture is said where it is asked for', async () => {
  light = { ...nothing, gparams: { files: [], others: [], weathers: [], ofCollision: null } }
  await show()
  await open('Rendering_Tab_Post_Effects')
  expect(said(/Bloom, FXAA/).elements()).toHaveLength(0)
  settings.Viewport_Rendering_Show_Status = true
  program.mock.emit({ kind: 'settings-changed', keys: [] })
  await expect.element(said(/Bloom, FXAA/)).toBeVisible()
  await expect.element(said(/-1.23 \(log2\), adjusted \+0.50 EV towards -0.25/)).toBeVisible()
  await expect.element(said(/Filmic, white point 2/)).toBeVisible()
  await open('Rendering_Tab_Shadows')
  await expect.element(said(/2 cascades, ending at 10, 42.3 m/)).toBeVisible()
  // It follows the picture
  look = { ...look, effects: [], shadowEnds: [] }
  await expect.element(said(text('Rendering_Shadow_Inactive'))).toBeVisible()
  await open('Rendering_Tab_BTL_Lights')
  await expect.element(said(/Lights near the camera: 7/)).toBeVisible()
})

test('what a map says can’t be set for the scene', async () => {
  look.isLitByMap = true
  settings.Viewport_Render_Mode = 0
  await show()
  await open('Menubar_Header_Scene_Lighting')
  await expect.element(field('Rendering_Sun_Intensity')).toBeDisabled()
  await expect.element(field('Menubar_Scene_Light_Brightness')).toBeEnabled()
  look = { ...look, isLitByMap: false }
  await expect.element(field('Rendering_Sun_Intensity')).toBeEnabled()
  // Editor mode has no wind, but it has grass
  await open('Menubar_Header_Materials')
  await expect.element(field('Menubar_Setting_Wind_Strength')).toBeDisabled()
  await expect.element(check('Menubar_Setting_Material_Layer_Blending')).toBeEnabled()
  await field('Rendering_Grass_Density').fill('9')
  await field('Menubar_Scene_Light_Brightness').click()
  expect(changes()).toEqual([{ MapEditor_Grass_Density: 4 }])
})
