import type { Component } from 'svelte'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { Settings } from '../../../bindings/sb-settings/settings'
import { ApiError, projectApi } from '$lib/api'
import type { MockHandlers } from '$lib/api/mock'
import { setTexts, startKit } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import { newSettings, texts } from '$lib/settings/testing'
import { startShell } from '$lib/shell'
import { fakeProgram, type FakeProgram } from '$lib/shell/testing'
import { menus, shortcuts } from '$lib/shell/define'
import { FakeSocket } from '$lib/viewport/canvas/tests/samples'
import Panel from '../Panel.test.svelte'
import { recorderFor } from '../recording/recorder.svelte'
import Contents from './Contents.svelte'
import { sharedOf } from './shared.svelte'
import { collisionChoices, filtersOf, presetFilters, regionName, supportedLayers } from './viewport-filters'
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

async function setup(more: MockHandlers = {}, game?: number) {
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
    'viewport/camera': () => ({
      mode: 'Perspective',
      speedSlow: 1,
      speedNormal: 5,
      speedFast: 15,
      speedFactor: 1,
      panSensitivity: 1,
      orthographicSize: 10,
      obliqueAngle: 45,
      obliqueScaling: 1,
      slice: false,
      sliceThickness: 1,
      sliceDistance: 0,
    }),
    'viewport/release': nothing,
    'map/viewport/open': () => ++opened,
    'map/viewport/sync': () => ({
      maps: 1,
      active: 'm10_00_00_00',
      visible: 3,
      objects: 4,
      meshes: 7,
      labels: [],
      docs: [1],
      regions: [
        { name: 'SFX', count: 2, shown: true },
        { name: 'Sound', count: 3, shown: false },
      ],
    }),
    'map/viewport/focus': nothing,
    'map/viewport/look-as': nothing,
    'map/viewport/frame': nothing,
    'map/viewport/region': nothing,
    'map/selection': () => ({ objects: selected, hasLights: false, hasOrder: false }),
    'map/contents/set-visible': nothing,
    'map/overlays/page': () => ({ ruler: null, patrol: null, radii: null, spheres: 0, tiles: false }),
    'map/overlays/draw': nothing,
    'map/navigation/maps': () => ({
      game: 'Nvm',
      maps: [],
      overlay: false,
      selected: null,
      version: null,
      stale: false,
      loading: false,
    }),
    'map/display/sync': nothing,
    'map/forbidden/overlay': nothing,
    'map/effects/refresh': nothing,
    'preview/animation/status': () => ({ supported: false, target: null, model: null, active: [] }),
    'preview/clips/status': () => ({ mode: 'Idle', name: '', seconds: 0, samples: 0 }),
    'preview/clips/start': nothing,
    ...more,
  } as MockHandlers)
  const id = game === undefined ? ++project : program.addProject('Layers', ['map'], game).id
  const kit = await startKit()
  setTexts(texts)
  stops = [await startShell(), kit.stop]
  const screen = await render(Panel, { of: Viewports as Component<Record<string, never>>, project: id })
  return { screen, shared: sharedOf(id) }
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

test('placement and framing follow the last canvas used, and closing it returns to the remaining canvas', async () => {
  const { screen, shared } = await setup()
  await expect.element(pieces()).toBeVisible()
  expect(sent('map/viewport/open')).toEqual([{ view: 0 }])
  expect(sent('map/viewport/focus')).toEqual([7])
  expect(choose('EDITOR_Close_Viewport').disabled).toBe(true)
  choose('EDITOR_Add_Viewport')
  await expect.poll(() => pieces().elements().length).toBe(2)
  expect(sent('map/viewport/focus')).toEqual([7, 8])
  await page
    .getByRole('button', { name: text('VIEWPORT_Editor_Frame_Selection'), exact: true })
    .first()
    .click()
  expect(sent('map/viewport/focus')).toEqual([7, 8, 7])
  expect(sent('map/viewport/frame')).toEqual([{ viewport: 7, scope: 'Selection' }])
  expect(sent('viewport/socket')).toHaveLength(2)
  choose('EDITOR_Close_Viewport')
  await vi.waitFor(() => expect(sent('viewport/release')).toEqual([7]))
  expect(sent('map/viewport/focus')).toEqual([7, 8, 7, 8])
  await vi.waitFor(() => expect(shared.activeViewport[0]).toBe(8))
  expect(choose('EDITOR_Close_Viewport').disabled).toBe(true)
  await screen.unmount()
  await vi.waitFor(() => expect(sent('viewport/release')).toEqual([7, 8]))
  expect(shared.activeViewport[0]).toBeUndefined()
})

test('map layer and marker colors update the same scene, and pipeline changes still reload it', async () => {
  await setup()
  await expect.element(pieces()).toBeVisible()
  const syncs = () => sent('map/viewport/sync')
  const change = async (keys: string[], reload = false) => {
    const before = syncs().length
    program.mock.emit({ kind: 'settings-changed', keys })
    await vi.waitFor(() => expect(syncs()).toHaveLength(before + 1))
    expect(syncs().at(-1)).toEqual({ viewport: 7, reload })
  }
  for (const key of [
    'Viewport_Collision_Color',
    'Viewport_High_Collision_Color',
    'Viewport_FallProtection_Collision_Color',
    'Viewport_Connect_Collision_Color',
    'Viewport_Sphere_Region_Highlight_Color',
    'Viewport_Region_Selection_Fill_Alpha',
    'Viewport_Spot_Light_Highlight_Color',
    'GFX_Renderable_LightProbeSphere_BaseColor',
    'GFX_Renderable_Default_Wireframe_Alpha',
  ])
    await change([key])
  await change(['Viewport_Collision_Color', 'Viewport_Collision_Opacity'], true)
  expect(sent('map/viewport/open')).toEqual([{ view: 0 }])
  expect(sent('viewport/release')).toEqual([])
  expect(sent('map/viewport/frame')).toEqual([])
})

test('the active map overlay names the destination of edits, with its alias when available', async () => {
  settings.Viewport_DisplayActiveMap = true
  let active: string | null = 'm10_00_00_00'
  let alias: string | undefined = 'High Wall'
  await setup({
    'map/viewport/sync': () => ({
      maps: 1,
      active,
      alias,
      visible: 3,
      objects: 4,
      meshes: 7,
      labels: [],
      docs: [1],
      regions: [],
    }),
  })
  const title = (name: string) =>
    page.getByText(text('VIEWPORT_Overlay_Active_Map').replace('{0}', name), { exact: true })
  const refresh = () => program.mock.emit({ kind: 'view-changed', project, view: 0, editor: 'map', change: 'Active' })
  await expect.element(title('m10_00_00_00: High Wall')).toBeVisible()
  active = 'm11_00_00_00'
  alias = undefined
  refresh()
  await expect.element(title(active)).toBeVisible()
  await expect.element(title('m10_00_00_00: High Wall')).not.toBeInTheDocument()
  settings.Viewport_DisplayActiveMap = false
  program.mock.emit({ kind: 'settings-changed', keys: ['Viewport_DisplayActiveMap'] })
  await expect.element(title(active)).not.toBeInTheDocument()
  active = null
  refresh()
  await vi.waitFor(() => expect(sent('map/viewport/sync')).toHaveLength(3))
  settings.Viewport_DisplayActiveMap = true
  program.mock.emit({ kind: 'settings-changed', keys: ['Viewport_DisplayActiveMap'] })
  await expect.element(title('m11_00_00_00')).not.toBeInTheDocument()
  expect(sent('map/viewport/open')).toEqual([{ view: 0 }])
})

test('the map overlay follows the active transform increments and toggles each hint independently', async () => {
  settings.Toolbar_Rotate_IncrementType = 2
  settings.Toolbar_Rotate_Increment_2 = 12.5
  settings.MapEditor_Selection_Position_IncrementType = 4
  settings.MapEditor_Selection_Position_Increment_4 = 0.75
  await setup()
  const rotation = text('VIEWPORT_Menubar_Toggle_Rotation_Increment')
  const translation = text('VIEWPORT_Menubar_Toggle_Translation_Increment')
  const hint = (value: string) => page.getByText(value, { exact: true })
  await expect.element(hint(rotation + ' 12.5°')).toBeVisible()
  await expect.element(hint(translation + ' 0.75')).toBeVisible()
  // A shortcut changes the active index. Editing a step changes its value in place.
  settings.Toolbar_Rotate_IncrementType = 1
  settings.MapEditor_Selection_Position_Increment_4 = 1.25
  program.mock.emit({
    kind: 'settings-changed',
    keys: ['Toolbar_Rotate_IncrementType', 'MapEditor_Selection_Position_Increment_4'],
  })
  const degree = hint(rotation + ' 45°')
  const distance = hint(translation + ' 1.25')
  await expect.element(degree).toBeVisible()
  await expect.element(distance).toBeVisible()
  await page.getByRole('button', { name: text('VIEWPORT_Menubar_Header_Settings'), exact: true }).click()
  await page.getByRole('menuitem', { name: text('VIEWPORT_Menubar_Header_Overlay'), exact: true }).click()
  const toggle = (name: string) => page.getByRole('menuitemcheckbox', { name, exact: true }).click()
  await toggle(rotation)
  await expect.element(degree).not.toBeInTheDocument()
  await expect.element(distance).toBeVisible()
  await toggle(translation)
  await expect.element(distance).not.toBeInTheDocument()
  await toggle(rotation)
  await expect.element(degree).toBeVisible()
  await expect.element(distance).not.toBeInTheDocument()
})

const layer = (name: string) =>
  page.getByRole('menuitemcheckbox', { name: text('VIEWPORT_Editor_Map_' + name), exact: true })

async function openLayers() {
  await expect.element(pieces()).toBeVisible()
  await page.getByRole('button', { name: text('VIEWPORT_Menubar_Header_Settings'), exact: true }).click()
  await page.getByRole('menuitem', { name: text('VIEWPORT_Editor_Map_Layers'), exact: true }).click()
}

test('a saved fall layer cannot hide the last DS3 layer, and the Model Editor follows the primary layer', async () => {
  settings.MapEditor_Display_Low_Collision = true
  settings.MapEditor_Display_High_Collision = false
  settings.MapEditor_Display_FallProtection_Collision = true
  await setup({}, 5)
  await openLayers()
  await expect.element(layer('Fall')).not.toBeInTheDocument()
  await expect.element(layer('Low')).toHaveAttribute('aria-disabled', 'true')
  await layer('High').click()
  await expect.element(layer('Low')).not.toHaveAttribute('aria-disabled')
  await layer('Low').click()
  await expect.element(layer('High')).toHaveAttribute('aria-disabled', 'true')
  await vi.waitFor(() =>
    expect(sent('settings/set')).toEqual([
      { values: { MapEditor_Display_High_Collision: true, CurrentHavokCollisionType: 0 } },
      { values: { MapEditor_Display_Low_Collision: false, CurrentHavokCollisionType: 1 } },
    ]),
  )
  expect(settings.MapEditor_Display_FallProtection_Collision).toBe(true)
})

test('ER can prepare collision layer preferences before any map files are loaded', async () => {
  settings.MapEditor_Display_Low_Collision = false
  settings.MapEditor_Display_High_Collision = true
  settings.MapEditor_Display_FallProtection_Collision = false
  await setup(
    {
      'map/viewport/sync': () => ({
        maps: 0,
        active: null,
        visible: 0,
        objects: 0,
        meshes: 0,
        labels: [],
        docs: [],
        regions: [],
      }),
    },
    8,
  )
  await openLayers()
  await layer('Fall').click()
  await expect.element(layer('High')).not.toHaveAttribute('aria-disabled')
  await layer('High').click()
  await expect.element(layer('Fall')).toHaveAttribute('aria-disabled', 'true')
  await vi.waitFor(() => expect(settings.CurrentHavokCollisionType).toBe(2))
  await layer('Low').click()
  await vi.waitFor(() => expect(settings.CurrentHavokCollisionType).toBe(0))
  expect(sent('map/havok/files')).toEqual([])
})

test('a game without supported map collision files has no collision layers menu', async () => {
  await setup({}, 0)
  await expect.element(pieces()).toBeVisible()
  await page.getByRole('button', { name: text('VIEWPORT_Menubar_Header_Settings'), exact: true }).click()
  await expect
    .element(page.getByRole('menuitem', { name: text('VIEWPORT_Editor_Map_Filters'), exact: true }))
    .toBeVisible()
  await expect
    .element(page.getByRole('menuitem', { name: text('VIEWPORT_Editor_Map_Layers'), exact: true }))
    .not.toBeInTheDocument()
  expect(sent('settings/set')).toEqual([])
})

test('unsupported games have no collision choices, and unsupported saved layers use the visible Low fallback', () => {
  for (const game of [undefined, 0, 11, 14]) expect(collisionChoices(supportedLayers(game), settings)).toEqual([])
  for (const game of [8, 9, 15, 16, 17]) expect(supportedLayers(game)).toEqual(['Low', 'High', 'FallProtection'])
  settings.MapEditor_Display_Low_Collision = false
  settings.MapEditor_Display_High_Collision = false
  settings.MapEditor_Display_FallProtection_Collision = true
  for (const game of [1, 2, 3, 4, 5, 6, 7, 10]) {
    const choices = collisionChoices(supportedLayers(game), settings)
    expect(choices).toEqual([
      { layer: 'Low', checked: true, change: undefined },
      {
        layer: 'High',
        checked: false,
        change: {
          MapEditor_Display_Low_Collision: true,
          MapEditor_Display_High_Collision: true,
          CurrentHavokCollisionType: 0,
        },
      },
    ])
  }
})

test('regions are shown by their types', async () => {
  await setup()
  await expect.element(pieces()).toBeVisible()
  const openTypes = async () => {
    await page.getByRole('button', { name: text('VIEWPORT_Menubar_Header_Settings'), exact: true }).click()
    await page.getByRole('menuitem', { name: text('VIEWPORT_Editor_Map_Regions'), exact: true }).click()
  }
  await openTypes()
  await page.getByRole('menuitemcheckbox', { name: 'SFX (2)', exact: true }).click()
  // It stays open for more
  await page.getByRole('menuitemcheckbox', { name: 'Sound (3)', exact: true }).click()
  await page.getByRole('menuitem', { name: text('MAP_Filters_Common_Toggle_Region_Visibility_OFF') }).click()
  await openTypes()
  await page.getByRole('menuitem', { name: text('MAP_Filters_Common_Toggle_Region_Visibility_ON') }).click()
  await vi.waitFor(() =>
    expect(sent('map/viewport/region')).toEqual([
      { viewport: 7, name: 'SFX', shown: false },
      { viewport: 7, name: 'Sound', shown: true },
      { viewport: 7, name: null, shown: false },
      { viewport: 7, name: null, shown: true },
    ]),
  )
})

test.each(['Idle', 'Unsaved'] as const)('a replacement recorder follows a pending save to %s', async (outcome) => {
  let mode: 'Saving' | 'Idle' | 'Unsaved' = 'Saving'
  const { screen } = await setup({
    'preview/clips/status': () => ({ mode, name: 'Walk', samples: 60, seconds: 2 }),
    'preview/clips/stop': () => {
      mode = 'Idle'
      return null
    },
  })
  await expect.element(pieces()).toBeVisible()
  const recorder = recorderFor(projectApi(project), 7)!
  await vi.waitFor(() => expect(recorder.status.mode).toBe('Saving'))
  expect(recorder.busy).toBe(true)
  await recorder.stop()
  expect(sent('preview/clips/stop')).toEqual([])
  mode = outcome
  await vi.waitFor(() => expect(recorder.status.mode).toBe(outcome))
  expect(recorder.busy).toBe(false)
  expect(recorder.polling).toBe(false)
  if (outcome === 'Unsaved') {
    expect(recorder.hasTake).toBe(true)
    await Promise.all([recorder.stop(), recorder.stop()])
    expect(recorder.status.mode).toBe('Idle')
  } else {
    expect(recorder.revision).toBe(1)
  }
  await screen.unmount()
  await vi.waitFor(() => expect(sent('viewport/release')).toEqual([7]))
  expect(sent('preview/clips/stop')).toEqual(outcome === 'Unsaved' ? [7] : [])
})

test('camera recording shortcuts belong to the active canvas without disarming the others', async () => {
  await setup()
  await expect.element(pieces()).toBeVisible()
  const api = projectApi(project)
  const first = recorderFor(api, 7)!
  first.setArmed(true)
  choose('EDITOR_Add_Viewport')
  await expect.poll(() => pieces().elements().length).toBe(2)
  recorderFor(api, 8)!.setArmed(true)
  const toggle = () =>
    [...shortcuts.values()].some(
      (action) => action.id === 'MapEditor_Camera_Record_Toggle' && action.run({ project, view: 0 } as never),
    )
  expect(toggle()).toBe(true)
  await vi.waitFor(() => expect(sent('preview/clips/start')).toEqual([8]))
  await pieces().first().click()
  expect(recorderFor(api, 7)).toBe(first)
  expect(first.armed).toBe(true)
  expect(toggle()).toBe(true)
  await vi.waitFor(() => expect(sent('preview/clips/start')).toEqual([8, 7]))
})

test('three more look along the axes', async () => {
  await setup()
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
  expect(sent('map/viewport/focus')).toEqual([7])
  // A later update of the maps must preserve any camera work in the additional views.
  program.mock.emit({ kind: 'view-changed', editor: 'map', project, view: 0, change: 'Filter' })
  await vi.waitFor(() => expect(sent('map/viewport/sync')).toHaveLength(8))
  expect(sent('map/viewport/look-as')).toHaveLength(3)
})

test('a viewport that comes too late is closed, and one that fails can be tried again', async () => {
  let answer = (_: number) => {}
  const { screen } = await setup({
    'map/viewport/open': () => new Promise<number>((resolve) => (answer = resolve)),
  })
  await vi.waitFor(() => expect(sent('map/viewport/open')).toHaveLength(1))
  await screen.unmount()
  answer(8)
  await vi.waitFor(() => expect(sent('viewport/release')).toEqual([8]))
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

test('a closed source leaves each additional camera orthographic after its initial load', async () => {
  await setup({
    'map/viewport/look-as': () => {
      throw new ApiError({ code: 'NotFound', message: 'The viewport is closed', details: null })
    },
    'viewport/set-camera': nothing,
  })
  await expect.element(pieces()).toBeVisible()
  choose('EDITOR_Add_Axis_Viewports')
  await vi.waitFor(() => expect(sent('viewport/set-camera')).toHaveLength(6))
  for (const [index, view] of ['Top', 'Front', 'Right'].entries()) {
    const viewport = index + 8
    expect(sent('viewport/set-camera')).toContainEqual({ viewport, change: { kind: 'mode', mode: 'Orthographic' } })
    expect(sent('viewport/set-camera')).toContainEqual({ viewport, change: { kind: 'view', view } })
  }
})

test('the filters are settings', async () => {
  settings.MapEditor_BasicFilter_MapPiece = true
  await setup()
  await expect.element(pieces()).toHaveAttribute('aria-pressed', 'true')
  await pieces().click()
  await expect.element(pieces()).toHaveAttribute('aria-pressed', 'false')
  expect(settings.MapEditor_BasicFilter_MapPiece).toBe(false)

  await page.getByRole('button', { name: text('VIEWPORT_Menubar_Header_Settings'), exact: true }).click()
  await page.getByRole('menuitem', { name: text('VIEWPORT_Editor_Map_Filters'), exact: true }).click()
  const entry = page.getByRole('menuitemcheckbox', { name: text('MAP_Filters_Map_Pieces_Title'), exact: true })
  await expect.element(entry).toHaveAttribute('aria-checked', 'false')
  await entry.click()
  await vi.waitFor(() => expect(settings.MapEditor_BasicFilter_MapPiece).toBe(true))
})

test('each canvas keeps the navigation overlay separate from the navmesh model setting', async () => {
  settings.MapEditor_BasicFilter_Navmesh = true
  await setup({
    'map/navigation/maps': () => ({
      game: 'Nvm',
      maps: [{ id: 1, name: 'm10', active: true, available: true, pending: false, files: true, view: 0 }],
      overlay: false,
      selected: 1,
      version: 1,
      stale: false,
      loading: false,
    }),
    'map/navigation/show': nothing,
  })
  const buttons = (key: string) => page.getByRole('button', { name: text(key), exact: true })
  const models = buttons('MAP_Filters_Navmesh_Models_Title')
  await expect.element(models).toBeVisible()
  choose('EDITOR_Add_Viewport')
  await expect.poll(() => models.elements().length).toBe(2)
  const overlay = buttons('MAP_Filters_Navmeshes_Title').first()
  await expect.element(overlay).toHaveAttribute('aria-pressed', 'false')
  await overlay.click()
  await vi.waitFor(() => expect(sent('map/navigation/show')).toEqual([{ view: 0, shown: true }]))
  expect(settings.MapEditor_BasicFilter_Navmesh).toBe(true)
  await models.first().click()
  await vi.waitFor(() => expect(settings.MapEditor_BasicFilter_Navmesh).toBe(false))
  await expect.element(models.last()).toHaveAttribute('aria-pressed', 'false')
})

test('the configured mouse button opens the contents actions for the selection or the map', async () => {
  const { shared } = await setup({
    ...fakeLists({ 'map/contents': [] }).handlers,
    'map/contents/info': () => ({
      map: 1,
      name: 'm10_00_00_00',
      root: 2,
      alias: '',
      needsVanilla: false,
      hasLightAtlases: false,
      problems: [],
      creatable: [{ kind: 'Part', class: 'Enemy', isThere: true }],
    }),
    'map/create/maps': () => [],
    'map/variant/supported': () => false,
    'map/selection/about': () => ({ count: 1, hasModel: true, hasLayer: false, partner: null }),
    'map/object/copy': () => ({ count: 1, text: 'Enemy', maps: ['m10_00_00_00'], open: [1] }),
    'map/object/create': nothing,
  })
  const contents = await render(Panel, { of: Contents as Component<Record<string, never>>, project })
  await expect.element(pieces()).toBeVisible()
  await vi.waitFor(() => expect(shared.viewportMenus.has(0)).toBe(true))
  const canvas = document.querySelector('canvas')!
  const press = (button: number) =>
    canvas.dispatchEvent(new PointerEvent('pointerdown', { button, clientX: 200, clientY: 300, bubbles: true }))
  const queries = sent('map/selection').length
  press(0)
  expect(sent('map/selection')).toHaveLength(queries)
  press(3)
  await page.getByRole('menuitem', { name: text('MAP_Viewport_Context_Frame_Map'), exact: true }).click()
  await vi.waitFor(() => expect(sent('map/viewport/frame')).toEqual([{ viewport: 7, scope: 'Active' }]))
  press(3)
  await page.getByRole('menuitem', { name: text('MAP_Contents_Create'), exact: true }).click()
  await page.getByRole('menuitem', { name: 'Part', exact: true }).click()
  await page.getByRole('menuitem', { name: 'Enemy', exact: true }).click()
  await vi.waitFor(() =>
    expect(sent('map/object/create')).toEqual([{ map: 1, kind: 'Part', class: 'Enemy', fields: [], at: null }]),
  )
  press(3)
  await page.getByRole('menuitem', { name: text('MAP_Viewport_Context_Show_All'), exact: true }).click()
  await vi.waitFor(() =>
    expect(sent('map/contents/set-visible')).toEqual([{ view: 0, object: null, sameType: false, visible: true }]),
  )
  selected = [20]
  press(3)
  await page.getByRole('menuitem', { name: text('MAP_Viewport_Context_Copy'), exact: true }).click()
  await vi.waitFor(() => expect(sent('map/object/copy')).toEqual([{ objects: [20] }]))
  await contents.unmount()
  expect(shared.viewportMenus.has(0)).toBe(false)
})

test('each game has its own filters', () => {
  setTexts(texts)
  expect(regionName(7, 'EnvironmentMapEffectBox')).toBe('Environment Map Effect')
  expect(regionName(9, 'AiInformationSharing')).toBe('AI Information Sharing')
  expect(regionName(8, 'PatrolRoute22')).toBe('Patrol Route 22')
  expect(regionName(4, 'Region0')).toBe('Region0')
  expect(regionName(undefined, 'CustomEffect22')).toBe('Custom Effect 22')
  const names = (game: number) => filtersOf(game).map(({ name }) => name.slice(12))
  expect(names(8)).toContain('Assets')
  expect(names(8)).toContain('Invasion_Points')
  expect(names(7)).toEqual(expect.arrayContaining(['Objects', 'Edge_Points', 'Walls', 'Dummy_Objects']))
  expect(names(4)).not.toContain('Dummy_Objects')
  expect(names(9)).toContain('Map_Limits')
  expect(names(9)).toContain('Nav_Volumes')
  expect(names(8)).not.toContain('Nav_Volumes')
  expect(names(8)).toContain('Navmeshes')
  for (const { name } of [4, 7, 8, 9].flatMap(filtersOf)) {
    expect(texts[`${name}_Title`]).toBeTruthy()
    expect(texts[`${name}_TT`]).toBeTruthy()
  }
})

test('presets preserve the render mask even for filters hidden in the current game', () => {
  const values = presetFilters(4 | 64 | 8388608 | 16777216)
  expect(values.MapEditor_BasicFilter_MapPiece).toBe(true)
  expect(values.MapEditor_BasicFilter_Navmesh).toBe(true)
  expect(values.MapEditor_BasicFilter_NavVolume).toBe(true)
  expect(values.MapEditor_BasicFilter_MapLimit).toBe(true)
  expect(values.MapEditor_BasicFilter_FogVolume).toBe(false)
  expect(values.MapEditor_BasicFilter_Wall).toBe(false)
})
