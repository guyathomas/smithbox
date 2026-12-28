import type { Component } from 'svelte'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { Settings } from '../../../bindings/sb-settings/settings'
import { ApiError, projectApi } from '$lib/api'
import type { MockHandlers } from '$lib/api/mock'
import { setTexts, startKit, type MenuItem } from '$lib/kit'
import { newSettings, texts } from '$lib/settings/testing'
import { startShell } from '$lib/shell'
import { fakeProgram, type FakeProgram } from '$lib/shell/testing'
import { menus } from '$lib/shell/define'
import { FakeSocket } from '$lib/viewport/canvas/tests/samples'
import Panel from '../Panel.test.svelte'
import { sharedOf } from '../ui/shared.svelte'
import { filtersOf } from './filters'
import Viewports from './Viewports.svelte'

const text = (key: string) => texts[key]!
const nothing = () => null

let program: FakeProgram
let settings: Settings
let selected: number[]
let stops: (() => void)[] = []
let project = 5400
let opened = 6

beforeEach(async () => {
  await page.viewport(1000, 750)
  FakeSocket.all = []
  FakeSocket.works = true
  vi.stubGlobal('WebSocket', FakeSocket)
  settings = newSettings()
  selected = []
  opened = 6
})
afterEach(() => {
  stops.splice(0).forEach((stop) => stop())
  vi.unstubAllGlobals()
})

async function setup(more: MockHandlers = {}) {
  program = fakeProgram({
    'settings/get': ({ keys }) =>
      Object.fromEntries((keys ?? Object.keys(settings)).map((key) => [key, settings[key as keyof Settings]])),
    'settings/set': ({ values }) => {
      Object.assign(settings, values)
      program.mock.emit({ kind: 'settings-changed', keys: Object.keys(values) })
      return null
    },
    'settings/localization': () => ({ language: 'English', texts }),
    'settings/keybinds': () => ({
      keys: [],
      mouse: [
        {
          id: 'MapEditor_Display_Viewport_Context_Menu',
          category: 'MapEditor',
          bindings: [{ key: 3, ctrl: false, shift: false, alt: false, text: 'Button1' }],
        },
      ],
    }),
    'viewport/socket': () => ({ port: 1, token: 't' }),
    'viewport/info': () => ({
      editor: 'map',
      hasGrids: true,
      lightVolumes: false,
      mapLighting: false,
      mapLightsOnly: false,
    }),
    'viewport/loads': () => ({ session: null, otherSessions: 0, categories: [], currentFile: null }),
    'map/viewport/open': () => ++opened,
    'map/viewport/close': nothing,
    'map/viewport/look-as': nothing,
    'map/viewport/frame': nothing,
    'map/viewport/frame-map': nothing,
    'map/viewport/placement': ({ viewport }) => ({ position: [viewport, 0, 0] }),
    'map/views': () => [{ view: 0, isActive: true, map: 'm10_00_00_00', objects: selected }],
    'map/selection': () => ({ objects: selected, hasLights: false, hasOrder: false }),
    'map/contents/set-visible': nothing,
    'map/regions/types': () => [
      { type: 'SFX', name: 'Effects', isVisible: true },
      { type: 'Sound', name: 'Sounds', isVisible: false },
    ],
    'map/regions/show': nothing,
    ...more,
  } as MockHandlers)
  const kit = await startKit()
  setTexts(texts)
  stops = [await startShell(), kit.stop]
  const id = ++project
  const screen = await render(Panel, { of: Viewports as Component<Record<string, never>>, project: id })
  return { screen, shared: sharedOf(id), api: projectApi(id) }
}
const sent = (name: string) => program.mock.calls.filter((call) => call.name === name).map((call) => call.args)
const pieces = () => page.getByRole('button', { name: text('MAP_Filters_Map_Pieces_Title'), exact: true })
/** In the View menu */
const choose = (key: string) => {
  const items = [...menus.values()].flatMap((menu) => menu.view?.({ project, view: 0 } as never) ?? [])
  const found = items.find((item) => item !== '-' && 'label' in item && item.label === text(key))
  if (!found || found === '-' || !('onselect' in found)) throw new Error(key)
  if (!found.disabled) found.onselect?.()
  return found
}

test('new objects and frames go to the viewport that was used last', async () => {
  const { screen, shared, api } = await setup()
  await expect.element(pieces()).toBeVisible()
  expect(sent('map/viewport/open')).toEqual([{ view: 0 }])
  expect(await shared.placement(api, 0)).toEqual([7, 0, 0])
  // The only one can't be closed
  expect(choose('EDITOR_Close_Viewport').disabled).toBe(true)

  choose('EDITOR_Add_Viewport')
  await expect.poll(() => pieces().elements().length).toBe(2)
  expect(await shared.placement(api, 0)).toEqual([8, 0, 0])
  await pieces().first().click()
  expect(await shared.placement(api, 0)).toEqual([7, 0, 0])
  await shared.frame(api, 0, [20])
  expect(sent('map/viewport/frame')).toEqual([{ viewport: 7, objects: [20] }])

  choose('EDITOR_Close_Viewport')
  await vi.waitFor(() => expect(sent('map/viewport/close')).toEqual([{ viewport: 7 }]))
  expect(await shared.placement(api, 0)).toEqual([8, 0, 0])
  await screen.unmount()
  await vi.waitFor(() => expect(sent('map/viewport/close')).toEqual([{ viewport: 7 }, { viewport: 8 }]))
  expect(await shared.placement(api, 0)).toBeNull()
})

test('regions are shown by their types', async () => {
  await setup()
  await expect.element(pieces()).toBeVisible()
  const openTypes = async () => {
    await page.getByRole('button', { name: text('VIEWPORT_Menubar_Header_Settings'), exact: true }).click()
    await page.getByRole('menuitem', { name: text('MAP_Filter_Header_Region_Visibility'), exact: true }).click()
  }
  await openTypes()
  await page.getByRole('menuitemcheckbox', { name: 'Effects', exact: true }).click()
  // It stays open for more
  await page.getByRole('menuitemcheckbox', { name: 'Sounds', exact: true }).click()
  await page.getByRole('menuitem', { name: text('MAP_Filters_Common_Toggle_Region_Visibility_OFF') }).click()
  await openTypes()
  await page.getByRole('menuitem', { name: text('MAP_Filters_Common_Toggle_Region_Visibility_ON') }).click()
  await vi.waitFor(() =>
    expect(sent('map/regions/show')).toEqual([
      { view: 0, type: 'SFX', isVisible: false },
      { view: 0, type: 'Sound', isVisible: true },
      { view: 0, type: null, isVisible: false },
      { view: 0, type: null, isVisible: true },
    ]),
  )
})

test('three more look along the axes', async () => {
  const { shared, api } = await setup()
  await expect.element(pieces()).toBeVisible()
  choose('EDITOR_Add_Axis_Viewports')
  await expect.poll(() => pieces().elements().length).toBe(4)
  await vi.waitFor(() =>
    expect(sent('map/viewport/look-as')).toEqual([
      { viewport: 8, other: 7, view: 'Top' },
      { viewport: 9, other: 7, view: 'Front' },
      { viewport: 10, other: 7, view: 'Right' },
    ]),
  )
  expect(await shared.placement(api, 0)).toEqual([7, 0, 0])
})

test('a viewport that comes too late is closed, and one that fails can be tried again', async () => {
  let answer = (_: number) => {}
  const { screen } = await setup({
    'map/viewport/open': () => new Promise<number>((resolve) => (answer = resolve)),
  })
  await vi.waitFor(() => expect(sent('map/viewport/open')).toHaveLength(1))
  await screen.unmount()
  answer(8)
  await vi.waitFor(() => expect(sent('map/viewport/close')).toEqual([{ viewport: 8 }]))
  stops.splice(0).forEach((stop) => stop())

  let isBroken = true
  await setup({
    'map/viewport/open': () => {
      if (isBroken) throw new ApiError({ code: 'Internal', message: 'No graphics card', details: null })
      return 7
    },
  })
  await expect.element(page.getByText('No graphics card')).toBeVisible()
  isBroken = false
  await page.getByRole('button', { name: text('EDITOR_Fault_Retry') }).click()
  await expect.element(pieces()).toBeVisible()
})

test('the filters are settings', async () => {
  settings.MapEditor_BasicFilter_MapPiece = true
  await setup()
  await expect.element(pieces()).toHaveAttribute('aria-pressed', 'true')
  await pieces().click()
  await expect.element(pieces()).toHaveAttribute('aria-pressed', 'false')
  expect(settings.MapEditor_BasicFilter_MapPiece).toBe(false)

  await page.getByRole('button', { name: text('VIEWPORT_Menubar_Header_Settings'), exact: true }).click()
  await page.getByRole('menuitem', { name: text('MAP_Filter_Header'), exact: true }).click()
  const entry = page.getByRole('menuitemcheckbox', { name: text('MAP_Filters_Map_Pieces_Title'), exact: true })
  await expect.element(entry).toHaveAttribute('aria-checked', 'false')
  await entry.click()
  await vi.waitFor(() => expect(settings.MapEditor_BasicFilter_MapPiece).toBe(true))
})

test('its menu is about the selection, or the map', async () => {
  const { shared } = await setup()
  await expect.element(pieces()).toBeVisible()
  const of = (label: string): MenuItem[] => [{ label, onselect: () => {} }]
  shared.menus[0] = { object: async () => of('About the object'), empty: () => of('Make one') }
  const canvas = document.querySelector('canvas')!
  const press = (button: number) =>
    canvas.dispatchEvent(new PointerEvent('pointerdown', { button, clientX: 200, clientY: 300, bubbles: true }))
  press(0)
  press(3)
  await page.getByRole('menuitem', { name: text('MAP_Viewport_Context_Frame_Map'), exact: true }).click()
  await vi.waitFor(() => expect(sent('map/viewport/frame-map')).toEqual([{ viewport: 7 }]))
  press(3)
  await expect.element(page.getByRole('menuitem', { name: 'Make one' })).toBeVisible()
  await page.getByRole('menuitem', { name: text('MAP_Viewport_Context_Show_All'), exact: true }).click()
  await vi.waitFor(() =>
    expect(sent('map/contents/set-visible')).toEqual([{ view: 0, object: null, sameType: false, visible: true }]),
  )
  selected = [20]
  press(3)
  await expect.element(page.getByRole('menuitem', { name: 'About the object' })).toBeVisible()
})

test('each game has its own filters', () => {
  const names = (game: number) => filtersOf(game).map(({ name }) => name.slice(12))
  expect(names(8)).toContain('Assets')
  expect(names(8)).toContain('Invasion_Points')
  expect(names(7)).toEqual(expect.arrayContaining(['Objects', 'Edge_Points', 'Walls', 'Dummy_Objects']))
  expect(names(4)).not.toContain('Dummy_Objects')
  expect(names(9)).toContain('Map_Limits')
  for (const { name } of [4, 7, 8, 9].flatMap(filtersOf)) {
    expect(texts[`${name}_Title`]).toBeTruthy()
    expect(texts[`${name}_TT`]).toBeTruthy()
  }
})
