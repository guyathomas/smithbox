import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { ModelLabel, ModelPicture, ViewportState } from '../../../bindings/ed-model/scene'
import type { Settings } from '../../../bindings/sb-settings/settings'
import { ApiError } from '$lib/api'
import type { MockHandlers } from '$lib/api/mock'
import { setTexts, startKit } from '$lib/kit'
import { newSettings, texts } from '$lib/settings/testing'
import { startShell } from '$lib/shell'
import { fakeProgram, type FakeProgram } from '$lib/shell/testing'
import { FakeSocket } from '$lib/viewport/canvas/tests/samples'
import Panel from '../Panel.test.svelte'
import { sharedOf } from '../ui/shared.svelte'
import Viewport from '../ui/Viewport.svelte'

const text = (key: string) => texts[key]!
const nothing = () => null
const label = (more: Partial<ModelLabel>): ModelLabel => ({
  selected: false,
  dummy: true,
  text: '100',
  position: [0, 0, 0],
  ...more,
})

let program: FakeProgram
let settings: Settings
let shown: ViewportState
let stops: (() => void)[] = []
let project = 3400

beforeEach(async () => {
  await page.viewport(1000, 750)
  FakeSocket.all = []
  FakeSocket.works = true
  vi.stubGlobal('WebSocket', FakeSocket)
  settings = newSettings()
  shown = { meshes: true, collision: true }
})
afterEach(() => {
  stops.splice(0).forEach((stop) => stop())
  vi.unstubAllGlobals()
})

function picture(): ModelPicture {
  const labels = []
  if (settings.ModelEditor_DisplayDummies && settings.ModelEditor_DisplayDummyLabels)
    labels.push(label({}), label({ text: '200', selected: true }), label({ text: '300', position: [-10, -10, -10] }))
  if (settings.ModelEditor_DisplayNodes && settings.ModelEditor_DisplayNodeLabels)
    labels.push(label({ text: 'Master', dummy: false }))
  return {
    doc: 11,
    meshes: 2,
    triangles: 5,
    characterParts: 0,
    previewParams: [],
    labels: labels.filter((label) => !settings.ModelEditor_Labels_Selected_Only || label.selected),
    labelScale: 1,
    angles: [0, 0, 0],
    spinning: false,
  }
}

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
    'viewport/socket': () => ({ port: 1, token: 't' }),
    'viewport/info': () => ({
      editor: 'model',
      hasGrids: true,
      lightVolumes: false,
      mapLighting: false,
      mapLightsOnly: false,
    }),
    'viewport/loads': () => ({ session: null, otherSessions: 0, categories: [], currentFile: null }),
    'model/viewport/open': () => 7,
    'viewport/release': nothing,
    'model/viewport/sync': picture,
    'preview/animation/status': () => ({ supported: true, target: null, model: null, active: [] }),
    'model/viewport/state': () => ({ ...shown }),
    'model/viewport/show': (args) => {
      shown = args.shown
      return null
    },
    'model/viewport/labels': () => picture().labels,
    ...more,
  })
  const id = game === undefined ? ++project : program.addProject('Sekiro', ['model'], game).id
  const kit = await startKit()
  setTexts(texts)
  stops = [await startShell(), kit.stop]
  const screen = await render(Panel, { of: Viewport, project: id })
  return { screen, viewports: sharedOf(id).viewports }
}
const sent = (name: string) => program.mock.calls.filter((call) => call.name === name).map((call) => call.args)
const quick = (key: string) => page.getByRole('button', { name: text(key), exact: true })

test('a view has a viewport as long as its panel is open', async () => {
  const { screen, viewports } = await setup()
  await expect.element(quick('MODEL_Framework_Filter_Mesh')).toBeVisible()
  expect(sent('model/viewport/open')).toEqual([{ view: 0 }])
  expect(viewports).toEqual({ 0: { id: 7, refresh: expect.any(Function) } })
  expect(sent('model/viewport/sync')).toEqual([{ viewport: 7, reload: false }])
  await screen.unmount()
  await vi.waitFor(() => expect(sent('viewport/release')).toEqual([7]))
  expect(viewports).toEqual({})
})

test('collision and marker colors refresh the existing model without a geometry reload', async () => {
  await setup()
  await expect.element(quick('MODEL_Framework_Filter_Mesh')).toBeVisible()
  const syncs = () => sent('model/viewport/sync')
  for (const key of [
    'Viewport_High_Collision_Color',
    'Viewport_Collision_Color',
    'Viewport_Bone_Marker_Base_Color',
    'Viewport_Dummy_Polygon_Highlight_Color',
    'GFX_Renderable_Default_Wireframe_Alpha',
  ]) {
    const before = syncs().length
    program.mock.emit({ kind: 'settings-changed', keys: [key] })
    await vi.waitFor(() => expect(syncs()).toHaveLength(before + 1))
    expect(syncs().at(-1)).toEqual({ viewport: 7, reload: false })
  }
  program.mock.emit({ kind: 'settings-changed', keys: ['Viewport_Collision_Color', 'Viewport_Collision_Opacity'] })
  await vi.waitFor(() => expect(syncs().at(-1)).toEqual({ viewport: 7, reload: true }))
  expect(sent('model/viewport/open')).toHaveLength(1)
  expect(sent('viewport/release')).toEqual([])
})

test('material edits settle together, saves refresh immediately, and closed views stay closed', async () => {
  const { screen } = await setup()
  await expect.element(quick('MODEL_Framework_Filter_Mesh')).toBeVisible()
  const syncs = () => sent('model/viewport/sync')
  const changed = (saved: boolean, id = project) => program.mock.emit({ kind: 'materials-changed', project: id, saved })
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
  try {
    changed(true, project + 1)
    changed(false)
    await vi.advanceTimersByTimeAsync(300)
    changed(false)
    await vi.advanceTimersByTimeAsync(349)
    expect(syncs()).toHaveLength(1)
    await vi.advanceTimersByTimeAsync(1)
    expect(syncs()).toHaveLength(2)
    changed(true)
    await vi.advanceTimersByTimeAsync(0)
    expect(syncs()).toEqual(Array(3).fill({ viewport: 7, reload: false }))
    changed(false)
    await screen.unmount()
    await vi.advanceTimersByTimeAsync(400)
    expect(syncs()).toHaveLength(3)
  } finally {
    vi.useRealTimers()
  }
})

test('rendering can start disabled and be enabled again without reopening the document', async () => {
  settings.Viewport_Enable_Rendering = false
  const { viewports } = await setup()
  const enable = quick('VIEWPORT_Menubar_Setting_Enable_Rendering')
  await expect.element(enable).toBeVisible()
  expect(sent('model/viewport/open')).toEqual([])
  expect(FakeSocket.all).toEqual([])
  await enable.click()
  await expect.element(quick('MODEL_Framework_Filter_Mesh')).toBeVisible()
  expect(settings.Viewport_Enable_Rendering).toBe(true)
  settings.Viewport_Frame_Rate = 30
  program.mock.emit({ kind: 'settings-changed', keys: ['Viewport_Frame_Rate'] })
  await quick('VIEWPORT_Menubar_Header_Settings').click()
  await page.getByRole('menuitem', { name: text('VIEWPORT_Menubar_Header_Rendering'), exact: true }).click()
  await page.getByRole('menuitem', { name: text('VIEWPORT_Menubar_Header_Rendering_General'), exact: true }).click()
  await page
    .getByRole('menuitemcheckbox', { name: text('VIEWPORT_Menubar_Setting_Enable_Rendering'), exact: true })
    .click()
  await expect.element(enable).toBeVisible()
  await vi.waitFor(() => expect(sent('viewport/release')).toEqual([7]))
  expect(viewports).toEqual({})
  expect(sent('model/viewport/open')).toHaveLength(1)
  await enable.click()
  await expect.element(quick('MODEL_Framework_Filter_Mesh')).toBeVisible()
  expect(sent('model/viewport/open')).toHaveLength(2)
})

test('a viewport that comes too late is closed', async () => {
  let answer = (_: number) => {}
  const { screen, viewports } = await setup({
    'model/viewport/open': () => new Promise<number>((resolve) => (answer = resolve)),
  })
  await vi.waitFor(() => expect(sent('model/viewport/open')).toHaveLength(1))
  await screen.unmount()
  answer(8)
  await vi.waitFor(() => expect(sent('viewport/release')).toEqual([8]))
  expect(sent('model/viewport/sync')).toEqual([])
  expect(viewports).toEqual({})
})

test('without a graphics card it can be tried again', async () => {
  let isBroken = true
  await setup({
    'model/viewport/open': () => {
      if (isBroken) throw new ApiError({ code: 'Internal', message: 'No graphics card', details: null })
      return 7
    },
  })
  await expect.element(page.getByText('No graphics card')).toBeVisible()
  isBroken = false
  await page.getByRole('button', { name: text('EDITOR_Fault_Retry') }).click()
  await expect.element(quick('MODEL_Framework_Filter_Mesh')).toBeVisible()
})

test('mesh and collision are local to the viewport, marker settings and the menu stay in sync', async () => {
  await setup()
  const mesh = quick('MODEL_Framework_Filter_Mesh')
  await expect.element(mesh).toHaveAttribute('aria-pressed', 'true')
  await expect.element(quick('MODEL_Framework_Filter_EdgePoints')).not.toBeInTheDocument()
  await mesh.click()
  await expect.element(mesh).toHaveAttribute('aria-pressed', 'false')
  await quick('MODEL_Framework_Filter_Collision').click()
  await vi.waitFor(() => expect(shown).toEqual({ meshes: false, collision: false }))
  expect(sent('settings/set')).toEqual([])
  // The markers are a setting, for all viewports
  const before = settings.ModelEditor_DisplayNodes
  await quick('MODEL_Framework_Filter_Bone').click()
  expect(settings.ModelEditor_DisplayNodes).toBe(!before)

  await page.getByRole('button', { name: text('VIEWPORT_Menubar_Header_Settings'), exact: true }).click()
  await page.getByRole('menuitem', { name: text('MODEL_Framework_Filters_Header'), exact: true }).click()
  const entry = page.getByRole('menuitemcheckbox', { name: text('MODEL_Framework_Filter_Mesh'), exact: true })
  await expect.element(entry).toHaveAttribute('aria-checked', 'false')
  await entry.click()
  await vi.waitFor(() => expect(shown.meshes).toBe(true))
  await expect.element(mesh).toHaveAttribute('aria-pressed', 'true')
})

test('Sekiro exposes the EDGE marker setting alongside the other quick filters', async () => {
  await setup({}, 7)
  const edge = quick('MODEL_Framework_Filter_EdgePoints')
  const before = settings.ModelEditor_DisplayEdgePoints
  await edge.click()
  await expect.element(edge).toHaveAttribute('aria-pressed', String(!before))
  expect(settings.ModelEditor_DisplayEdgePoints).toBe(!before)
  expect(sent('model/viewport/show')).toEqual([])
})

test('labels lie over the picture', async () => {
  settings.ModelEditor_DisplayDummies = true
  settings.ModelEditor_DisplayDummyLabels = true
  settings.ModelEditor_DisplayNodes = true
  settings.ModelEditor_DisplayNodeLabels = false
  settings.ModelEditor_Labels_Selected_Only = false
  await setup()
  await expect.element(quick('MODEL_Framework_Filter_Mesh')).toBeVisible()
  await vi.waitFor(() => expect(FakeSocket.last.requests.length).toBeGreaterThan(0))
  FakeSocket.last.give({ width: 90, height: 60 })
  await expect.element(page.getByText('200', { exact: true })).toBeVisible()
  await expect.element(page.getByText('100', { exact: true })).toBeVisible()
  // One is behind the camera, the other of a kind that has none
  await expect.element(page.getByText('300', { exact: true })).not.toBeInTheDocument()
  await expect.element(page.getByText('Master', { exact: true })).not.toBeInTheDocument()

  settings.ModelEditor_Labels_Selected_Only = true
  settings.ModelEditor_DisplayNodeLabels = true
  program.mock.emit({ kind: 'settings-changed', keys: [] })
  await expect.element(page.getByText('100', { exact: true })).not.toBeInTheDocument()
  await expect.element(page.getByText('200', { exact: true })).toBeVisible()
})

test('bone and dummy names follow their own live base colors, even with numeric names or selection', async () => {
  settings.Viewport_Dummy_Polygon_Base_Color = { X: 1, Y: 0, Z: 0 }
  settings.Viewport_Bone_Marker_Base_Color = { X: 0, Y: 1, Z: 0 }
  await setup({
    'model/viewport/sync': () => ({
      ...picture(),
      labels: [label({ selected: true }), label({ text: '123', dummy: false })],
    }),
  })
  await vi.waitFor(() => expect(FakeSocket.last.requests.length).toBeGreaterThan(0))
  FakeSocket.last.give({ width: 90, height: 60 })
  const dummy = page.getByText('100', { exact: true })
  const bone = page.getByText('123', { exact: true })
  await expect.element(dummy).toHaveStyle({ color: 'rgb(255, 0, 0)' })
  await expect.element(bone).toHaveStyle({ color: 'rgb(0, 255, 0)' })
  settings.Viewport_Bone_Marker_Base_Color = { X: 0, Y: 0.5, Z: 1 }
  program.mock.emit({ kind: 'settings-changed', keys: ['Viewport_Bone_Marker_Base_Color'] })
  await expect.element(bone).toHaveStyle({ color: 'rgb(0, 128, 255)' })
  await expect.element(dummy).toHaveStyle({ color: 'rgb(255, 0, 0)' })
  expect(sent('model/viewport/open')).toHaveLength(1)
  expect(sent('model/viewport/sync')).not.toContainEqual({ viewport: 7, reload: true })
})

test('spinning refreshes the labels without reloading geometry', async () => {
  await setup({
    'model/viewport/sync': () => ({ ...picture(), labels: [label({})], spinning: true }),
    'model/viewport/labels': () => [label({ text: 'turning' })],
  })
  await vi.waitFor(() => expect(FakeSocket.last.requests.length).toBeGreaterThan(0))
  FakeSocket.last.give({ width: 90, height: 60 })
  await expect.element(page.getByText('turning', { exact: true })).toBeVisible()
  expect(sent('model/viewport/labels')[0]).toBe(7)
  expect(sent('model/viewport/sync')).toHaveLength(1)
})

test('the first filter change preserves the other saved viewport flags', async () => {
  let answer = (_: ViewportState) => {}
  await setup({
    'model/viewport/state': () => new Promise<ViewportState>((resolve) => (answer = resolve)),
  })
  const mesh = quick('MODEL_Framework_Filter_Mesh')
  await expect.element(mesh).toBeDisabled()
  answer({ meshes: true, collision: false })
  await expect.element(quick('MODEL_Framework_Filter_Collision')).toHaveAttribute('aria-pressed', 'false')
  await mesh.click()
  expect(sent('model/viewport/show')).toEqual([{ viewport: 7, shown: { meshes: false, collision: false } }])
})

test('while mesh uploads are paused, undo and structure changes still synchronize the active document', async () => {
  settings.ModelEditor_Viewport_Live_Preview = false
  await setup()
  await expect.element(quick('MODEL_Framework_Filter_Mesh')).toBeVisible()
  const changed = (doc: number, kind: 'Edit' | 'Undo', version: number) =>
    program.mock.emit({
      kind: 'doc-changed',
      project,
      cause: { kind, history: { editor: 'model', view: 0 } },
      docs: [doc],
      ids: 'All',
      version,
    })
  changed(99, 'Edit', 1)
  changed(11, 'Edit', 2)
  await vi.waitFor(() => expect(sent('model/viewport/sync')).toHaveLength(2))
  changed(11, 'Undo', 3)
  await vi.waitFor(() => expect(sent('model/viewport/sync')).toHaveLength(3))
  await quick('MODEL_Editor_Viewport_Refresh').click()
  await vi.waitFor(() => expect(sent('model/viewport/sync').at(-1)).toEqual({ viewport: 7, reload: true }))
})

test('a temporary gizmo drag moves labels without requesting new geometry and cancellation restores them', async () => {
  await setup({
    'model/viewport/sync': () => ({ ...picture(), labels: [label({ text: 'at rest' })] }),
    'model/viewport/labels': () => [label({ text: 'dragging' })],
  })
  await vi.waitFor(() => expect(FakeSocket.last.requests.length).toBeGreaterThan(0))
  FakeSocket.last.give({ width: 90, height: 60 })
  await expect.element(page.getByText('at rest', { exact: true })).toBeVisible()
  const canvas = document.querySelector('canvas')!
  canvas.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, buttons: 1 }))
  await expect.element(page.getByText('dragging', { exact: true })).toBeVisible()
  canvas.dispatchEvent(new PointerEvent('pointercancel', { bubbles: true }))
  await expect.element(page.getByText('at rest', { exact: true })).toBeVisible()
  expect(sent('model/viewport/sync')).toHaveLength(1)
})

test('a saved hidden mesh preference can be overridden in one viewport', async () => {
  settings.ModelEditor_ViewMeshes = false
  shown.meshes = false
  await setup({
    'model/viewport/sync': () => ({ ...picture(), meshes: shown.meshes ? 2 : 0 }),
  })
  const mesh = quick('MODEL_Framework_Filter_Mesh')
  await expect.element(mesh).toHaveAttribute('aria-pressed', 'false')
  await mesh.click()
  await vi.waitFor(() => expect(shown.meshes).toBe(true))
  await vi.waitFor(() => expect(sent('model/viewport/sync').at(-1)).toEqual({ viewport: 7, reload: true }))
  expect(sent('settings/set')).toEqual([])
  expect(settings.ModelEditor_ViewMeshes).toBe(false)
})
