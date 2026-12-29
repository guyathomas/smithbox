import { expect, test, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { ProjectApi } from '$lib/api'
import { setTexts, startKit } from '$lib/kit'
import { newSettings, texts } from '$lib/settings/testing'
import { startShell } from '$lib/shell'
import { fakeProgram } from '$lib/shell/testing'
import { FakeSocket } from '$lib/viewport/canvas/tests/samples'
import type { Control, TaePicture, TaeStatus } from '../../../bindings/ed-tae/viewport'
import Panel from '../ui/Panel.test.svelte'
import { invalidation, Transport } from './transport.svelte'
import Viewport from './Viewport.svelte'

const pose = (animation: number, time = 0): TaeStatus => ({
  combo: null,
  next: null,
  media: {
    sounds: 0,
    missingSounds: 0,
    rumbling: 0,
    cues: 0,
    running: 0,
    missing: 0,
    particles: 0,
    loading: false,
    magicCues: 0,
    magicRunning: 0,
    magicMissing: 0,
    duration: 0,
    tracks: 0,
    damage: 0,
    warnings: 0,
  },
  animation,
  time,
  duration: 2,
  frameDuration: 1 / 60,
  playing: false,
  pending: false,
  looping: true,
  speed: 1,
  rate: 1,
  speedEvent: null,
  disabled: [],
  style: 1,
  turn: 0,
  turning: false,
  opacity: 1,
  blend: 0,
  overlays: 0,
  meshes: true,
  markers: 0,
  labels: [],
  error: null,
})

function fixture() {
  const pending: { args: Control | number; resolve: (value: TaeStatus) => void }[] = []
  const api = {
    call(_name: string, args: Control | number) {
      return new Promise<TaeStatus>((resolve) => pending.push({ args, resolve }))
    },
  } as unknown as ProjectApi
  const transport = new Transport(api, 8)
  const attach = (animation: number) => transport.attach({ status: pose(animation) } as TaePicture)
  attach(4)
  return { pending, transport, attach }
}

test('only a current poll may advance the combo at its cut', async () => {
  const { pending, transport, attach } = fixture()
  try {
    const before = transport.poll()
    attach(9)
    pending[0]!.resolve({ ...pose(4), combo: 0, next: 2 })
    await before
    expect(pending).toHaveLength(1)
    const now = transport.poll()
    pending[1]!.resolve({ ...pose(9), combo: 1, next: 3 })
    await vi.waitFor(() => expect(pending).toHaveLength(3))
    expect(pending[2]!.args).toEqual({ viewport: 8, ticket: 3 })
    pending[2]!.resolve(pose(9))
    await now
  } finally {
    transport.dispose()
  }
})

test('consecutive seeks coalesce without dropping a step or rolling back the cursor', async () => {
  const { pending, transport } = fixture()
  try {
    transport.send({ kind: 'Seek', seconds: 0.25 })
    transport.send({ kind: 'Seek', seconds: 0.5 })
    transport.send({ kind: 'Seek', seconds: 1 })
    transport.send({ kind: 'Step', frames: 1 })
    expect(transport.status?.time).toBeCloseTo(61 / 60)
    expect(pending).toHaveLength(1)
    pending[0]!.resolve(pose(4, 0.25))
    await vi.waitFor(() => expect(pending).toHaveLength(2))
    expect(pending[1]!.args).toMatchObject({ animation: 4, action: { kind: 'Seek', seconds: 1 } })
    expect(transport.status?.time).toBeCloseTo(61 / 60)
    pending[1]!.resolve(pose(4, 1))
    await vi.waitFor(() => expect(pending).toHaveLength(3))
    expect(pending[2]!.args).toMatchObject({ action: { kind: 'Step', frames: 1 } })
    pending[2]!.resolve(pose(4, 61 / 60))
    await Promise.resolve()
    expect(transport.status?.time).toBeCloseTo(61 / 60)
  } finally {
    transport.dispose()
  }
})

test('a delayed poll and edits for the last selected animation cannot replace the current one', async () => {
  const { pending, transport, attach } = fixture()
  try {
    const before = transport.poll()
    transport.send({ kind: 'Play', playing: true })
    transport.send({ kind: 'Loop', enabled: false })
    pending[0]!.resolve(pose(4, 1))
    await before
    expect(transport.status?.playing).toBe(true)
    attach(9)
    pending[1]!.resolve(pose(4, 1))
    await Promise.resolve()
    expect(transport.status?.animation).toBe(9)
    expect(pending).toHaveLength(2)
  } finally {
    transport.dispose()
  }
})

test('selection, wardrobe and resource changes invalidate only the relevant view', () => {
  const check = invalidation(5, () => 2)
  const selection = { kind: 'view-changed', editor: 'tae', project: 5, view: 2, change: 'Selection' } as const
  expect(check(selection, undefined)).toBe(true)
  expect(check({ ...selection, view: 9 }, undefined)).toBe(false)
  expect(
    check(
      { kind: 'doc-changed', project: 5, docs: [22], version: 2, cause: { kind: 'Replace' }, ids: 'All' },
      undefined,
    ),
  ).toBe(true)
  expect(
    check(
      { kind: 'doc-changed', project: 7, docs: [22], version: 2, cause: { kind: 'Replace' }, ids: 'All' },
      undefined,
    ),
  ).toBe(false)
  expect(check({ kind: 'settings-changed', keys: ['Viewport_Enable_Texturing'] }, undefined)).toBe('reload')
  expect(check({ kind: 'settings-changed', keys: ['GFX_Renderable_Default_Wireframe_Alpha'] }, undefined)).toBe(true)
  expect(check({ kind: 'settings-changed', keys: ['Viewport_Dummy_Polygon_Base_Color'] }, undefined)).toBe(true)
  for (const group of ['Characters', 'Objects', 'Parts']) {
    expect(check({ kind: 'settings-changed', keys: [`ModelEditor_ModelLoad_${group}`] }, undefined)).toBe('reload')
  }
  expect(check({ kind: 'settings-changed', keys: ['TimeActEditor_Sim_Speed_Events'] }, undefined)).toBe(true)
  expect(check({ kind: 'settings-changed', keys: ['ProjectileEditor_UseEnemyAttacks'] }, undefined)).toBe(true)
  expect(check({ kind: 'settings-changed', keys: ['FxEditor_Viewport_Light_Brightness'] }, undefined)).toBe(true)
})

test('marker sizes redraw the current rig and labels rescale without reloading the actor', async () => {
  const settings = newSettings()
  settings.ModelEditor_LabelScale = 0.25
  settings.Viewport_Bone_Marker_Base_Color = { X: 1, Y: 0, Z: 1 }
  settings.Viewport_Dummy_Polygon_Base_Color = { X: 0, Y: 1, Z: 1 }
  const status = pose(4)
  status.labels = [
    { text: 'Hand', position: [0, 0, 0], selected: false, dummy: false },
    { text: '401', position: [0, 0, 0], selected: false, dummy: true },
  ]
  const program = fakeProgram({
    'settings/get': () => ({ ...settings }),
    'settings/set': ({ values }) => {
      Object.assign(settings, values)
      program.mock.emit({ kind: 'settings-changed', keys: Object.keys(values) })
      return null
    },
    'settings/localization': () => ({ language: 'English', texts }),
    'viewport/socket': () => ({ port: 1, token: 't' }),
    'viewport/info': () => ({
      editor: 'tae',
      hasGrids: true,
      lightVolumes: false,
      mapLighting: false,
      mapLightsOnly: false,
    }),
    'viewport/loads': () => ({ session: null, otherSessions: 0, categories: [], currentFile: null }),
    'tae/viewport/open': () => 8,
    'tae/viewport/sync': () => ({ status, loaded: true }) as TaePicture,
    'tae/viewport/status': () => status,
    'viewport/release': () => null,
  })
  const syncs = () => program.mock.calls.filter((call) => call.name === 'tae/viewport/sync').map((call) => call.args)
  FakeSocket.all = []
  FakeSocket.works = true
  vi.stubGlobal('WebSocket', FakeSocket)
  const kit = await startKit()
  setTexts(texts)
  const stop = await startShell()
  try {
    await page.viewport(1200, 800)
    const screen = await render(Panel, { of: Viewport, view: 0 })
    await vi.waitFor(() => expect(FakeSocket.last.requests.length).toBeGreaterThan(0))
    FakeSocket.last.give({ width: 90, height: 60 })
    const label = page.getByText('Hand', { exact: true })
    await expect.element(label).toBeVisible()
    await expect.element(label).toHaveStyle({ color: 'rgb(255, 0, 255)' })
    const dummy = page.getByText('401', { exact: true })
    await expect.element(dummy).toHaveStyle({ color: 'rgb(0, 255, 255)' })
    const size = () => parseFloat(getComputedStyle(label.element()).fontSize)
    const small = size()
    const name = (id: string) => ({ name: texts['VIEWPORT_Menubar_' + id]!, exact: true })
    await page.getByRole('button', name('Header_Settings')).click()
    await page.getByRole('menuitem', name('Header_Settings')).click()
    await page.getByRole('menuitem', name('Header_Display_Nodes')).click()
    const change = async (id: string, value: string) => {
      await page.getByRole('textbox', name('Setting_' + id)).fill(value)
      await userEvent.keyboard('{Enter}')
    }
    await change('Label_Scale', '5')
    await vi.waitFor(() => expect(size() / small).toBeCloseTo(20))
    expect(syncs()).toEqual([{ viewport: 8, reload: false }])
    for (const key of ['Dummy_Size', 'Node_Size']) {
      const count = syncs().length
      await change(key, '0.25')
      await vi.waitFor(() => expect(syncs()).toHaveLength(count + 1))
      expect(syncs().at(-1)).toEqual({ viewport: 8, reload: false })
    }
    settings.Viewport_Dummy_Polygon_Base_Color = { X: 1, Y: 1, Z: 0 }
    program.mock.emit({ kind: 'settings-changed', keys: ['Viewport_Dummy_Polygon_Base_Color'] })
    await expect.element(dummy).toHaveStyle({ color: 'rgb(255, 255, 0)' })
    await expect.element(label).toHaveStyle({ color: 'rgb(255, 0, 255)' })
    expect(syncs()).not.toContainEqual({ viewport: 8, reload: true })
    await screen.unmount()
  } finally {
    stop()
    kit.stop()
    vi.unstubAllGlobals()
  }
})
