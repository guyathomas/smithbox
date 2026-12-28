import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { setTexts, startKit } from '$lib/kit'
import { newSettings, texts } from '$lib/settings/testing'
import { startShell } from '$lib/shell'
import { fakeProgram } from '$lib/shell/testing'
import type { Page } from '../../../../bindings/ed-map/scene'
import * as controls from '../rendering/controls'
import { byArea, environment, selectRows } from '../rendering/sources'
import Rendering from './Rendering.svelte'

let settings = newSettings()
let stops: (() => void)[] = []
let project: number
let data: Page

beforeEach(async () => {
  await page.viewport(850, 850)
  settings = newSettings()
  settings.Viewport_Render_Mode = 1
  settings.Viewport_Map_Lighting = true
  settings.Viewport_Map_Lighting_Weather = 0
  data = {
    game: 'ER',
    editor: 'map',
    supported: true,
    hasTimes: true,
    hasProbes: false,
    hasDol: false,
    inRange: 25,
    shaded: 5,
    perPart: 0,
    partCount: 0,
    cascades: [15, 90],
    rain: null,
    effects: [],
    drawSelected: null,
    file: 'm10_00_0000',
    collisionFile: 'm10_00_0300',
    chain: ['m10_00_0000', 'm00_00_0000'],
    channels: [['SunDiffuse', '0.02 0.03 0.18', '']],
    sources: [],
    volumeCount: 3,
    autoExposure: 0.5,
    details: {
      map: 'm10_00_00_00',
      maps: ['m10_00_00_00'],
      candidates: ['m10_00_0000'],
      files: ['m00_00_0000', 'm10_00_0000', 'm10_00_0300'],
      filesByMap: [['m10_00_00_00', 'm10_00_0000']],
      weathers: [[2, 'Rain']],
      drawRows: [],
      mostUsed: [0, 0, 0, 0, 0],
      volumes: [1, 3],
      median: 3,
      volume: 3,
      bakes: [0, 1, 0.75],
    },
  }
  const program = fakeProgram({
    'settings/get': () => settings,
    'settings/localization': () => ({ language: 'English', texts }),
    'settings/set': ({ values }) => {
      Object.assign(settings, values)
      program.mock.emit({ kind: 'settings-changed', keys: Object.keys(values) })
      return null
    },
    'viewport/camera': () => ({
      mode: 'Perspective',
      speedSlow: 1,
      speedNormal: 20,
      speedFast: 200,
      speedFactor: 1,
      panSensitivity: 10,
      orthographicSize: 100,
      obliqueAngle: 45,
      obliqueScaling: 0.5,
      slice: false,
      sliceThickness: 10,
      sliceDistance: 25.125,
    }),
    'viewport/info': () => ({
      editor: data.editor,
      hasGrids: true,
      lightVolumes: true,
      mapLighting: true,
      mapLightsOnly: false,
    }),
    'map/viewport/meter': () => ({ ev: 1, target: 1.2, meanLog: 0.32, settled: false }),
    'map/viewport/rendering': (id) => {
      expect(id).toBe(7)
      return structuredClone(data)
    },
  })
  project = program.addProject('Lights', ['map']).id
  const kit = await startKit()
  setTexts(texts)
  stops = [kit.stop, await startShell()]
})
afterEach(() => {
  const keys = stops.splice(0).reverse()
  keys.forEach((fn) => fn())
})

const button = (key: string) => page.getByRole('button', { name: texts[key]!, exact: true })

test('a collision chooses a GPARAM and the seven presets use game hours', async () => {
  await render(Rendering, { project })
  await button('VIEWPORT_Menubar_Map_Lighting_From_Collision').click()
  await vi.waitFor(() => expect(settings.Viewport_Map_Lighting_File).toBe('m10_00_0300'))
  await button('MAP_Lighting_Timezone_Deep_Night_B').click()
  await vi.waitFor(() => expect(settings.Viewport_Map_Lighting_Hours).toBe(22.5))
  expect(byArea(data.details)).toEqual(['m10_00_0000', 'm00_00_0000', 'm10_00_0300'])
  expect(environment('m11_00_00_00')).toEqual({
    Viewport_Environment_Map: 'm11_00_00_00',
    Viewport_Environment_Volume: -1,
  })
})

test('DrawParam can use all the selected rows then reset to area defaults', async () => {
  data.game = 'DES'
  data.hasTimes = false
  data.drawSelected = [23, 11, 6, 7, 4]
  data.details.drawRows = data.drawSelected.map((row) => [[row, 'Lamp']])
  await render(Rendering, { project })
  await button('VIEWPORT_Rendering_DrawParam_From_Part').click()
  await vi.waitFor(() => expect(settings).toMatchObject(selectRows(data.drawSelected!)))
  expect(settings.Viewport_Map_DrawParam_Light_Row).toBe(23)
  expect(settings.Viewport_Map_DrawParam_Fog_Row).toBe(4)
  await button('VIEWPORT_Rendering_DrawParam_Most_Used_All').click()
  await vi.waitFor(() => expect(settings).toMatchObject(selectRows()))
})

test('every field resolves to a real setting and label', () => {
  const names = new Set<string>()
  for (const list of Object.values(controls)) {
    if (!Array.isArray(list)) continue
    for (const field of list) {
      expect(names.has(field.name), field.name).toBe(false)
      names.add(field.name)
      expect(settings[field.name], field.name).toBeDefined()
      expect(texts[field.text], field.text).toBeTruthy()
      if (field.kind === 'menu') {
        for (const choice of field.choices) {
          if (typeof choice === 'string') expect(texts[choice], choice).toBeTruthy()
        }
      }
    }
  }
  expect(names.size).toBeGreaterThan(70)
})
