import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { ModelLabel } from '../../../bindings/ed-model/scene'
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
import { placeOf } from './labels'
import Viewport from './Viewport.svelte'

const text = (key: string) => texts[key]!
const nothing = () => null
const label = (more: Partial<ModelLabel>): ModelLabel => ({
  object: 1,
  isDummy: true,
  isSelected: false,
  text: '100',
  at: [0, 0, 0],
  ...more,
})

let program: FakeProgram
let settings: Settings
let shown: { meshes: boolean; collision: boolean }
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
    'model/viewport/close': nothing,
    'model/viewport/state': () => ({ ...shown }),
    'model/viewport/show': (args) => {
      shown = args.shown
      return null
    },
    'model/viewport/labels': () => [
      label({}),
      label({ object: 2, text: '200', isSelected: true }),
      label({ object: 3, text: '300', at: [-10, -10, -10] }),
      label({ object: 4, text: 'Master', isDummy: false }),
    ],
    ...more,
  })
  const kit = await startKit()
  setTexts(texts)
  stops = [await startShell(), kit.stop]
  const id = ++project
  const screen = await render(Panel, { of: Viewport, project: id })
  return { screen, viewports: sharedOf(id).viewports }
}
const sent = (name: string) => program.mock.calls.filter((call) => call.name === name).map((call) => call.args)
const quick = (key: string) => page.getByRole('button', { name: text(key), exact: true })

test('a view has a viewport as long as its panel is open', async () => {
  const { screen, viewports } = await setup()
  await expect.element(quick('MODEL_Framework_Filter_Mesh')).toBeVisible()
  expect(sent('model/viewport/open')).toEqual([{ view: 0 }])
  expect(viewports).toEqual({ 0: 7 })
  await screen.unmount()
  await vi.waitFor(() => expect(sent('model/viewport/close')).toEqual([{ viewport: 7 }]))
  expect(viewports).toEqual({})
})

test('a viewport that comes too late is closed', async () => {
  let answer = (_: number) => {}
  const { screen, viewports } = await setup({
    'model/viewport/open': () => new Promise<number>((resolve) => (answer = resolve)),
  })
  await vi.waitFor(() => expect(sent('model/viewport/open')).toHaveLength(1))
  await screen.unmount()
  answer(8)
  await vi.waitFor(() => expect(sent('model/viewport/close')).toEqual([{ viewport: 8 }]))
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

test('what is shown', async () => {
  await setup()
  const mesh = quick('MODEL_Framework_Filter_Mesh')
  await expect.element(mesh).toHaveAttribute('aria-pressed', 'true')
  await mesh.click()
  await expect.element(mesh).toHaveAttribute('aria-pressed', 'false')
  await quick('MODEL_Framework_Filter_Collision').click()
  await vi.waitFor(() => expect(shown).toEqual({ meshes: false, collision: false }))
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

test('where a label is', () => {
  // One that looks along +z, with a right angle
  const view = new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 2, 1])
  const projection = new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 1, 0, 0, -1, 0])
  const at = (...place: ModelLabel['at']) => placeOf(place, { view, projection })
  expect(at(0, 0, 0)).toEqual({ left: 0.5, top: 0.5 })
  expect(at(1, 1, 0)).toEqual({ left: 0.75, top: 0.25 })
  expect(at(0, 0, -3)).toBeUndefined()
  expect(at(3, 0, 0)).toBeUndefined()
})
