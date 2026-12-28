import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { MockHandlers } from '$lib/api/mock'
import { setTexts, startKit } from '$lib/kit'
import { newSettings, texts } from '$lib/settings/testing'
import { startShell } from '$lib/shell'
import { toolId, toolsOf } from '$lib/shell/define'
import { fakeProgram, type FakeProgram } from '$lib/shell/testing'
import type { Settings } from '../../../../bindings/sb-settings/settings'
import type {
  CameraState,
  FrameNumbers,
  GridState,
  GridsState,
  Progress,
  ResourceRow,
  ViewportInfo,
} from '../../../../bindings/sb-render/viewport_ui'
import { FakeSocket } from '../../canvas/tests/samples'
import { CameraPanel, GridPanel, ResourceMonitor } from '..'
import { scaleOf } from '../scale'
import { controlMenu, viewportTools } from '../tools'
import Editor from './Editor.svelte'
import Rendering from './Rendering.svelte'

const nothing: Progress = { session: null, otherSessions: 0, categories: [], currentFile: null }

let program: FakeProgram
let settings: Settings
let info: ViewportInfo
let camera: CameraState
let grids: GridsState
let loads: Progress
let rows: ResourceRow[]
let numbers: FrameNumbers
let stops: (() => void)[] = []

const grid = (grid: GridState['grid']): GridState => ({
  grid,
  visible: grid === 'Primary',
  position: [1.23456, 0, -2],
  rotation: [0, 90, 0],
  color: [1, 0.5, 0],
  squareSize: 0.5,
  squares: 10,
  width: 10,
  followsCamera: false,
})

beforeEach(async () => {
  await page.viewport(1000, 700)
  FakeSocket.all = []
  FakeSocket.works = true
  vi.stubGlobal('WebSocket', FakeSocket)
  settings = newSettings()
  info = { editor: 'map', hasGrids: true, lightVolumes: true, mapLighting: true, mapLightsOnly: false }
  camera = {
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
  }
  grids = { current: 'Primary', moving: false, grids: [grid('Primary'), grid('Secondary'), grid('Tertiary')] }
  loads = nothing
  rows = []
  numbers = { cull: 0.1234, build: 0.5, total: 2, visible: 1234, vertices: 20, indices: 7 }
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
    'settings/localization': () => ({ language: 'English', texts }),
    'viewport/socket': () => ({ port: 1, token: 't' }),
    'viewport/info': () => info,
    'viewport/camera': () => camera,
    'viewport/set-camera': () => null,
    'viewport/grids': () => grids,
    'viewport/set-grid': () => null,
    'viewport/loads': () => loads,
    'viewport/frame-times': () => numbers,
    'viewport/resources': ({ tab, filter }) =>
      rows.filter((row) => row.name.includes(filter) && (tab === 'Resources' || row.kind !== 'Texture')),
    'viewport/unload-resource': ({ name }) => {
      rows = rows.map((row) => (row.name === name ? { ...row, access: null } : row))
      return null
    },
  }
  program = fakeProgram(more)
  const kit = await startKit()
  setTexts(texts)
  stops = [kit.stop, await startShell()]
})

afterEach(() => {
  // A key instead of a text is one that nobody has written
  const keys = document.body.innerHTML.match(/\b(VIEWPORT|REND|MODEL|KEY|KIT)_\w+/g)
  stops
    .splice(0)
    .reverse()
    .forEach((stop) => stop())
  vi.unstubAllGlobals()
  expect(keys).toBeNull()
})

const calls = (name: string) => program.mock.calls.filter((call) => call.name === name).map((call) => call.args)
const changes = () => calls('settings/set').map((args) => (args as { values: unknown }).values)
const cameraChanges = () => calls('viewport/set-camera').map((args) => (args as { change: unknown }).change)
const text = (key: string) => texts[key]!
const entry = (key: string) => page.getByRole('menuitem', { name: text(key), exact: true })
/** Its name can end with its key. */
const toggle = (key: string) => page.getByRole('menuitemcheckbox', { name: new RegExp(`^${text(key)}( \\S+)?$`) })
const field = (key: string) => page.getByRole('textbox', { name: text(key), exact: true })
const button = (key: string) => page.getByRole('button', { name: text(key), exact: true })
const tell = (change: 'Camera' | 'Grids' | 'Loads') =>
  program.mock.emit({ kind: 'viewport-changed', viewport: 1, change })

async function show(props: { onmark?: () => void } = {}) {
  const { container } = await render(Editor, { viewport: 1, ...props })
  Object.assign((container as HTMLElement).style, { width: '900px', height: '600px' })
  await expect.element(button('VIEWPORT_Menubar_Header_Settings')).toBeVisible()
  await vi.waitFor(() => expect(FakeSocket.last.requests.at(-1)?.size[0]).toBe(900))
  return container as HTMLElement
}

/** Opens the menu, and in it one after the other. */
async function open(...keys: string[]) {
  await button('VIEWPORT_Menubar_Header_Settings').click()
  for (const key of keys) await entry(key).click()
}

test('the menu changes the settings and keeps open', async () => {
  await show()
  await open('VIEWPORT_Menubar_Header_Overlay')
  await toggle('VIEWPORT_Menubar_Toggle_Controls').click()
  expect(changes()).toEqual([{ Viewport_DisplayControls: !newSettings().Viewport_DisplayControls }])
  const orb = toggle('VIEWPORT_Menubar_Toggle_Placement_Orb')
  await expect.element(orb).toHaveAttribute('aria-checked', 'false')
  await orb.click()
  await expect.element(orb).toHaveAttribute('aria-checked', 'true')
  expect(changes().at(-1)).toEqual({ DisplayPlacementOrb: true })
  await expect.element(toggle('VIEWPORT_Menubar_Toggle_Compass')).toBeVisible()
  await entry('VIEWPORT_Menubar_Header_Gizmos').click()
  await entry('VIEWPORT_Gizmo_Menu_Header_Mode').click()
  await toggle('VIEWPORT_Gizmo_Menu_Action_Rotate').click()
  expect(settings.Viewport_Gizmo_Mode).toBe(1)
  await expect.element(toggle('VIEWPORT_Gizmo_Menu_Action_Rotate')).toHaveAttribute('aria-checked', 'true')
  await expect.element(toggle('VIEWPORT_Gizmo_Menu_Action_Translate')).toHaveAttribute('aria-checked', 'false')
  // Another menu begins with nothing open in it
  await entry('VIEWPORT_Menubar_Header_Rendering').click()
  await expect.element(entry('VIEWPORT_Menubar_Header_Rendering_TextureMode')).toBeVisible()
  await expect.element(page.getByRole('menuitemcheckbox')).not.toBeInTheDocument()
})

test('fields in a menu are reached by the keyboard', async () => {
  await show()
  await open('VIEWPORT_Menubar_Header_Rendering', 'VIEWPORT_Menubar_Header_Rendering_WireframeMode')
  await expect.element(toggle('VIEWPORT_Menubar_Setting_Wireframe')).toHaveFocus()
  await userEvent.keyboard('{Tab}{Tab}')
  await expect.element(field('VIEWPORT_Menubar_Setting_Wireframe_Opacity')).toHaveFocus()
  await userEvent.keyboard('{ControlOrMeta>}a{/ControlOrMeta}7{Tab}')
  expect(changes()).toEqual([{ Viewport_Wireframe_Line_Opacity: 1 }])
  await expect.element(field('VIEWPORT_Menubar_Setting_Wireframe_Width')).toHaveFocus()
  await userEvent.keyboard('{Tab}')
  await expect.element(page.getByRole('menu').first()).not.toBeInTheDocument()
})

test('what Game mode decides is only changed in Game mode', async () => {
  settings.Viewport_Render_Mode = 0
  await show()
  await open('VIEWPORT_Menubar_Header_Rendering', 'VIEWPORT_Menubar_Header_Rendering_General')
  await expect.element(page.getByText(text('VIEWPORT_Menubar_Setting_Game_Mode_Only'))).toBeVisible()
  await expect.element(toggle('VIEWPORT_Menubar_Setting_Enable_Shadows')).toHaveAttribute('aria-disabled', 'true')
  await userEvent.keyboard('{Escape}{Escape}{Escape}')
  await button('VIEWPORT_Menubar_Setting_Render_Mode_Editor').click()
  expect(settings.Viewport_Render_Mode).toBe(1)
  await expect.element(button('VIEWPORT_Menubar_Setting_Render_Mode_Game')).toBeVisible()
  await open('VIEWPORT_Menubar_Header_Rendering', 'VIEWPORT_Menubar_Header_Rendering_General')
  await expect.element(toggle('VIEWPORT_Menubar_Setting_Enable_Shadows')).not.toHaveAttribute('aria-disabled')
  await expect.element(toggle('VIEWPORT_Menubar_Setting_Enable_Global_Illumination')).toBeVisible()
})

test('each editor has its own entries', async () => {
  info = { editor: 'model', hasGrids: false, lightVolumes: false, mapLighting: false, mapLightsOnly: false }
  const onmark = vi.fn()
  await show({ onmark })
  await page.getByRole('button', { name: 'Quick' }).click()
  expect(onmark).toHaveBeenCalledOnce()
  await button('VIEWPORT_Menubar_Header_Settings').click()
  const names = page
    .getByRole('menuitem')
    .elements()
    .map((element) => element.querySelector('.label')!.textContent)
  expect(names).toEqual(['Play', 'Overlay', 'Gizmos', 'Filters', 'Rendering', 'Settings'])
  await entry('VIEWPORT_Menubar_Header_Overlay').click()
  await expect.element(toggle('VIEWPORT_Menubar_Toggle_Placement_Orb')).not.toBeInTheDocument()
  await entry('VIEWPORT_Menubar_Header_Settings').click()
  await entry('VIEWPORT_Menubar_Header_Display_Nodes').click()
  await field('VIEWPORT_Menubar_Setting_Dummy_Size').fill('0,5')
  await userEvent.keyboard('{Enter}')
  expect(settings.DummyMeshSize).toBe(0.5)
  await entry('VIEWPORT_Menubar_Header_Rendering').click()
  await entry('VIEWPORT_Menubar_Header_Rendering_General').click()
  await expect.element(toggle('VIEWPORT_Menubar_Setting_Enable_Lighting')).not.toBeInTheDocument()
  await expect.element(toggle('VIEWPORT_Menubar_Setting_Enable_Model_Masks')).not.toBeInTheDocument()
})

test('rendering sections share visibility and keep active debug selectors available', async () => {
  settings.Viewport_Render_Mode = 1
  settings.Viewport_Map_Lighting = true
  settings.Viewport_Lighting_Debug_View = 1
  settings.Viewport_Post_Surface_View = 0
  program.mock.use({
    'map/viewport/meter': () => null,
    'map/viewport/rendering': () => ({
      game: 'ER',
      editor: 'map',
      supported: true,
      hasTimes: false,
      hasProbes: false,
      hasDol: false,
      inRange: 0,
      shaded: 0,
      perPart: 0,
      partCount: 0,
      cascades: [],
      rain: null,
      effects: [],
      drawSelected: null,
      file: 'm10_00_0000',
      collisionFile: null,
      chain: [],
      channels: [['SunDiffuse', '0.02 0.03 0.18', '']],
      sources: [],
      volumeCount: 0,
      autoExposure: null,
      details: {
        map: 'm10_00_00_00',
        maps: ['m10_00_00_00'],
        candidates: [],
        files: [],
        filesByMap: [],
        weathers: [],
        drawRows: [],
        mostUsed: [0, 0, 0, 0, 0],
        volumes: [],
        median: null,
        volume: null,
        bakes: null,
      },
    }),
  })
  const project = program.addProject('Lighting', ['map']).id
  await render(Rendering, { project })
  const status = button('VIEWPORT_Rendering_Section_Status')
  const resolved = button('VIEWPORT_Rendering_Section_Resolved_Values')
  const debug = button('VIEWPORT_Rendering_Section_Debug')
  const view = (key: string) => page.getByRole('combobox', { name: new RegExp(`^${text(key)}:`) })
  await expect.element(debug.first()).toHaveAttribute('aria-pressed', 'false')
  await expect.element(view('VIEWPORT_Menubar_Map_Lighting_Debug_View')).toBeVisible()
  await page.getByText(text('VIEWPORT_Rendering_Tab_Post_Effects'), { exact: true }).first().click()
  await expect.element(view('VIEWPORT_Rendering_Post_Surface_View')).not.toBeInTheDocument()
  await debug.first().click()
  await expect.element(view('VIEWPORT_Rendering_Post_Surface_View')).toBeVisible()
  await status.last().click()
  await expect.element(status.first()).toHaveAttribute('aria-pressed', 'false')
  await resolved.last().click()
  await expect.element(resolved.first()).toHaveAttribute('aria-pressed', 'true')
  await expect.element(page.getByText('0.02 0.03 0.18')).toBeVisible()
  expect(changes()).toEqual([
    { Viewport_Rendering_Show_Debug: true },
    { Viewport_Rendering_Show_Status: false },
    { Viewport_Rendering_Show_Resolved_Values: true },
  ])
})

test('the text over the picture follows the camera and the settings', async () => {
  Object.assign(settings, { Viewport_DisplayControls: false, Viewport_Display_Profiling: true })
  await show()
  await expect.element(page.getByText('Cull time: 0.12 ms')).toBeVisible()
  await expect.element(page.getByText('Visible objects: 1234')).toBeVisible()
  await expect.element(page.getByText('Own line')).toBeVisible()
  await expect.element(page.getByText(/ m thick/)).not.toBeInTheDocument()
  camera = { ...camera, mode: 'Orthographic', slice: true }
  tell('Camera')
  await expect.element(page.getByText('Slice: 10 m thick, 25.13 m ahead')).toBeVisible()
  FakeSocket.last.give({ width: 90, height: 60 })
  // The camera of the samples has 5.25 there, so a metre is 157.5 pixels
  await expect.element(page.getByText('50 cm', { exact: true })).toBeVisible()
  await expect.element(page.getByText('Picture 1')).toBeVisible()
})

test('narrow docks keep the centre clear and the camera controls available on demand', async () => {
  Object.assign(settings, { Viewport_DisplayControls: true, Viewport_Display_Profiling: true })
  const dock = await show()
  const controls = page.getByText(/Hold a mouse button/)
  await expect.element(controls).toBeVisible()
  Object.assign(dock.style, { width: '250px', height: '400px' })
  await expect.element(controls).not.toBeVisible()
  const readings = page.getByText('Cull time: 0.12 ms')
  await expect.element(readings).toBeVisible()
  const canvas = dock.querySelector('canvas')!.getBoundingClientRect()
  expect(readings.element().getBoundingClientRect().top).toBeGreaterThan(canvas.top + canvas.height / 2)
  const hint = button('VIEWPORT_Menubar_Toggle_Controls')
  await hint.click()
  const note = page.getByRole('note', { name: text('VIEWPORT_Menubar_Toggle_Controls') })
  await expect.element(note).toBeVisible()
  expect(note.element().textContent).toContain('Hold a mouse button')
  const control = hint.element() as HTMLElement
  control.focus()
  await userEvent.keyboard('{Escape}')
  await expect.element(hint).toHaveAttribute('aria-expanded', 'false')
  Object.assign(dock.style, { width: '900px', height: '600px' })
  await expect.element(controls).toBeVisible()
  expect(changes()).toEqual([])
})

test('the bar is the longest round number that fits', () => {
  const scale = (metres: number, height: number) => scaleOf([0, 0, 0, 0, 0, 2 / metres], height)
  expect(scale(100, 1000)).toEqual({ width: 100, text: '10 m' })
  expect(scale(15, 1000)).toEqual({ width: expect.closeTo(133.33, 1), text: '2 m' })
  expect(scale(0.4, 600)).toEqual({ width: expect.closeTo(150, 1), text: '10 cm' })
  expect(scale(20_000, 1000)).toEqual({ width: expect.closeTo(100, 1), text: '2 km' })
  expect(scale(Infinity, 1000)).toBeUndefined()
})

test('what is loaded is shown below the picture', async () => {
  await show()
  const panel = page.getByRole('region', { name: /^Loading/ })
  await expect.element(panel).not.toBeInTheDocument()
  loads = {
    session: 'm60_42_36_00',
    otherSessions: 2,
    currentFile: 'aeg099_510.flver',
    categories: [
      { name: 'Map pieces', state: 'done', loaded: 9, total: 9, isEstimate: false },
      { name: 'Assets', state: 'loading', loaded: 30, total: 120, isEstimate: true },
      { name: 'Characters', state: 'waiting', loaded: 0, total: 0, isEstimate: true },
    ],
  }
  tell('Loads')
  await expect.element(page.getByText('Loading m60_42_36_00 (+2 more)')).toBeVisible()
  const bar = (name: string) => page.getByRole('progressbar', { name })
  await expect.element(bar('Assets')).toHaveAttribute('aria-valuenow', '25')
  await expect.element(bar('Assets')).toHaveTextContent('30 / ~120')
  await expect.element(bar('Characters')).toHaveTextContent(text('REND_Load_Panel_Waiting'))
  await vi.waitFor(() => expect(FakeSocket.last.requests.at(-1)!.size[1]).toBeLessThan(550))
  loads = nothing
  tell('Loads')
  await expect.element(panel).not.toBeInTheDocument()
})

test('the camera panel has what its mode has', async () => {
  await render(CameraPanel, { viewport: 1 })
  await expect.element(field('VIEWPORT_Menubar_Camera_FOV')).toBeVisible()
  await expect.element(page.getByRole('region', { name: text('VIEWPORT_Menubar_Slice') })).not.toBeInTheDocument()
  await field('VIEWPORT_Menubar_Camera_FOV').fill('500')
  await userEvent.keyboard('{Enter}')
  expect(changes()).toEqual([{ Viewport_Camera_FOV: 140 }])
  await button('VIEWPORT_ENUM_PresetView_Top').click()
  await field('VIEWPORT_Menubar_Camera_Speed_Fast').fill('300')
  await userEvent.keyboard('{Enter}')
  expect(cameraChanges()).toEqual([
    { kind: 'view', view: 'Top' },
    { kind: 'value', value: 'speedFast', to: 300 },
  ])
  camera = { ...camera, mode: 'Oblique' }
  tell('Camera')
  await expect.element(field('VIEWPORT_Menubar_Slice_Thickness')).toBeDisabled()
  await expect.element(field('VIEWPORT_Menubar_Camera_FOV')).not.toBeInTheDocument()
  await button('VIEWPORT_Menubar_Oblique_Cavalier').click()
  expect(cameraChanges().at(-1)).toEqual({ kind: 'oblique', preset: 'Cavalier' })
})

test('a number of the camera changes while it is dragged', async () => {
  camera.mode = 'Orthographic'
  await render(CameraPanel, { viewport: 1 })
  await expect.element(field('VIEWPORT_Menubar_Ortho_Size')).toHaveValue('100')
  const grip = field('VIEWPORT_Menubar_Ortho_Size').element().closest('.number')!.querySelector('.handle')!
  // A pointer that only exists in the test can't be captured
  grip.setPointerCapture = () => {}
  const { x, y } = grip.getBoundingClientRect()
  const event = (type: string, at: number) =>
    new PointerEvent(type, { bubbles: true, isPrimary: true, pointerId: 1, buttons: 1, clientX: at, clientY: y + 5 })
  grip.dispatchEvent(event('pointerdown', x + 5))
  window.dispatchEvent(event('pointermove', x + 75))
  await vi.waitFor(() => expect(cameraChanges()).toEqual([{ kind: 'value', value: 'orthographicSize', to: 201 }]))
  // It comes back late, and the field stays with the mouse
  camera = { ...camera, orthographicSize: 150 }
  tell('Camera')
  window.dispatchEvent(event('pointermove', x + 105))
  await expect.element(field('VIEWPORT_Menubar_Ortho_Size')).toHaveValue('270')
  window.dispatchEvent(event('pointerup', x + 105))
  await vi.waitFor(() => expect(cameraChanges().at(-1)).toMatchObject({ to: 270 }))
})

test('the grids', async () => {
  await render(GridPanel, { viewport: 1 })
  await expect
    .element(page.getByText(`${text('VIEWPORT_GridConfig_Grid_Position_Header')}: 1.235, 0, -2`))
    .toBeVisible()
  await expect.element(page.getByRole('img', { name: text('VIEWPORT_GridConfig_Selector_Snap_TT') })).toBeVisible()
  await button('VIEWPORT_GridConfig_Action_Move_Grid').click()
  await button('VIEWPORT_GridConfig_Secondary_Grid_Header').click()
  grids = { ...grids, current: 'Secondary', moving: true }
  tell('Grids')
  await expect.element(page.getByRole('img', { name: text('VIEWPORT_GridConfig_Selector_Moving_TT') })).toBeVisible()
  await field('VIEWPORT_GridConfig_Size').fill('0')
  await userEvent.keyboard('{Enter}')
  await field('VIEWPORT_GridConfig_Opacity').fill('0')
  await userEvent.keyboard('{Enter}')
  expect(calls('viewport/set-grid')).toEqual([
    { viewport: 1, grid: 'Primary', change: { kind: 'toggleMoving' } },
    { viewport: 1, grid: 'Secondary', change: { kind: 'select' } },
    { viewport: 1, grid: 'Secondary', change: { kind: 'squares', count: 1 } },
  ])
  expect(changes()).toEqual([{ Viewport_Grid_Opacity: 0.05 }])
})

test('map and model reserve the resource monitor for developers, with one rendering tool each', () => {
  const labels = (editor: string, developer: boolean) =>
    controlMenu(editor, developer).flatMap((item) => (item !== '-' && 'label' in item ? [item.label] : []))
  for (const editor of ['map', 'model']) {
    viewportTools(editor)
    for (const tool of ['rendering', 'resources', 'grids']) {
      expect(toolId(`${editor}/${tool}`)).toBe(`${editor}/viewport-${tool}`)
    }
    expect(toolsOf(editor).filter(([, tool]) => tool.title === 'VIEWPORT_Rendering_Tool_Header')).toHaveLength(1)
    expect(labels(editor, false)).not.toContain(texts.REND_Tool_Resource_Monitor)
    expect(labels(editor, true)).toContain(texts.REND_Tool_Resource_Monitor)
    expect(labels(editor, true).filter((name) => name === texts.VIEWPORT_Rendering_Tool_Header)).toHaveLength(1)
  }
  expect(labels('gparam', false)).toContain(texts.VIEWPORT_Editor_Resources)
})

test('the resource monitor lists and unloads', async () => {
  rows = [
    { pool: 'main', kind: 'Model', name: 'c0000', access: 'Drawing', uses: 2 },
    { pool: 'main', kind: 'Texture', name: 'c0000_a', access: 'Drawing', uses: 0 },
    { pool: 'main', kind: 'Model', name: 'aeg001', access: null, uses: 1 },
  ]
  await render(ResourceMonitor, { viewport: 1 })
  await expect.element(page.getByRole('button', { name: 'c0000_a' })).toBeVisible()
  await page
    .getByRole('button', { name: text('REND_Listener_Tab_Action_Unload_TT') })
    .first()
    .click()
  expect(calls('viewport/unload-resource')).toEqual([{ viewport: 1, pool: 'main', kind: 'Model', name: 'c0000' }])
  await vi.waitFor(() => expect(page.getByText(text('REND_Listener_Tab_Unloaded_State')).elements()).toHaveLength(2))
  await page.getByRole('tab', { name: text('REND_Tool_Mesh_Provider_Tab') }).click()
  await expect.element(page.getByRole('button', { name: 'c0000_a' })).not.toBeInTheDocument()
  await page.getByRole('textbox').fill('aeg')
  await expect.element(page.getByRole('button', { name: 'c0000' })).not.toBeInTheDocument()
  await expect.element(page.getByRole('button', { name: 'aeg001' })).toBeVisible()
})
