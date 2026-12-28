import { expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { isAction } from '$lib/kit/menu'
import type { Settings } from '../../../bindings/sb-settings/settings'
import type { FxPicture, FxStatus } from '../../../bindings/ed-fx/viewport'
import Panel from '../Panel.test.svelte'
import TestPreview from './TestPreview.svelte'
import { previewMenu } from './controls'
import { Playback } from './playback.svelte'
import { ApiError, projectApi } from '$lib/api'

setTexts({
  FX_PreviewTool_Status_Counts: '{0} particles, {1} nodes',
  FX_PreviewTool_Forces_Active: '{0} volumes',
  FX_PreviewTool_Swing_Radius_Format: 'radius %.2f m',
})
const status: FxStatus = {
  time: 1.25,
  playing: true,
  external: [
    [0, 0],
    [1, 0.5],
  ],
  state: 2,
  terminated: false,
  finished: false,
  nodes: 12,
  particles: 120,
  cap: null,
  proxyMissing: false,
  markers: 12,
  selected: true,
  volumes: 3,
  error: null,
  stats: {
    active: 1,
    missing: 0,
    particles: 120,
    billboards: 89,
    segments: 2,
    batches: 3,
    screenEffects: false,
    models: 1,
    lights: 0,
    drawnLights: 0,
  },
}

test('controls target their viewport and external IDs, and disabling live edits rolls them back', async () => {
  const mock = mockBackend({
    'settings/get': () => ({ FxEditor_Live_Preview: true, FxEditor_Preview_Motion: 2 }),
    'settings/set': () => null,
    'live/cancel': () => null,
    'fx/viewport/status': () => status,
    'fx/viewport/control': () => null,
  })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  await render(Panel, { of: TestPreview, project: 705 })
  await expect.element(page.getByText('120 particles, 12 nodes')).toBeInTheDocument()
  await expect.element(page.getByText('3 volumes')).toBeInTheDocument()
  await expect.element(page.getByText('radius 1.00 m')).toBeInTheDocument()
  await page.getByRole('button', { name: 'FX_PreviewTool_Pause' }).click()
  await page.getByRole('button', { name: 'FX_PreviewTool_Restart' }).click()
  await page.getByRole('button', { name: 'FX_PreviewTool_External_Remove_TT' }).nth(1).click()
  expect(sent('fx/viewport/control')).toEqual([
    { viewport: 7, action: { kind: 'playing', value: false } },
    { viewport: 7, action: { kind: 'restart' } },
    { viewport: 7, action: { kind: 'external', id: 1, value: null } },
  ])
  await page.getByRole('checkbox', { name: 'FX_PreviewTool_Live_Preview' }).click()
  expect(sent('live/cancel')).toEqual([{ editor: 'fx', view: 0 }])
  expect(sent('settings/set')).toEqual([{ values: { FxEditor_Live_Preview: false } }])
})

test('the viewport menu edits the display, forces and playback settings and reverts live edits in its own view', async () => {
  const mock = mockBackend({ 'live/cancel': () => null })
  const change = vi.fn(async () => {})
  const menu = previewMenu(projectApi(707), 3, {
    value: {
      FxEditor_Live_Preview: true,
      FxEditor_Preview_Wind: true,
      FxEditor_Viewport_Display_Lights: true,
    } as Settings,
    error: undefined,
    change,
  }).filter(isAction)
  const actions = menu.flatMap((item) => item.items?.filter(isAction) ?? [item])
  const click = (label: string) => {
    const action = actions.find((item) => item.label === label)
    expect(action?.onselect, label).toBeDefined()
    action?.onselect?.()
  }
  click('FX_Cog_Auto_Frame')
  click('FX_PreviewTool_Loop')
  click('FX_PreviewTool_Display_Lights')
  click('FX_PreviewTool_Effect_Forces')
  click('FX_PreviewTool_Wind')
  expect(mock.calls).toHaveLength(0)
  click('FX_PreviewTool_Live_Preview')
  await vi.waitFor(() =>
    expect(mock.calls).toEqual([{ project: 707, name: 'live/cancel', args: { editor: 'fx', view: 3 } }]),
  )
  expect(change.mock.calls).toEqual([
    [{ FxEditor_Viewport_Auto_Frame: true }],
    [{ FxEditor_Playback_Loop: true }],
    [{ FxEditor_Viewport_Display_Lights: false }],
    [{ FxEditor_Preview_Effect_Forces: true }],
    [{ FxEditor_Preview_Wind: false }],
    [{ FxEditor_Live_Preview: false }],
  ])
})

test('scrubbing to a new time skips intermediate seeks while a frame is pending', async () => {
  let release!: () => void
  const waiting = new Promise<void>((resolve) => {
    release = resolve
  })
  const mock = mockBackend({
    'fx/viewport/status': () => status,
    'fx/viewport/control': async () => {
      await waiting
      return null
    },
  })
  const player = new Playback(projectApi(706), 7)
  const loading = player.seek(0.1)
  await player.seek(0.2)
  await player.seek(0.3)
  release()
  await loading
  await vi.waitFor(() =>
    expect(mock.calls.filter((c) => c.name === 'fx/viewport/control').map((c) => c.args)).toEqual([
      { viewport: 7, action: { kind: 'seek', time: 0.1 } },
      { viewport: 7, action: { kind: 'seek', time: 0.3 } },
    ]),
  )
})

test('a queued scrub cannot pause the newly selected effect or report its predecessor’s error', async () => {
  const picture = (doc: number): FxPicture => ({
    doc,
    effect: 1000 + doc,
    nodes: 1,
    shapes: 0,
    state: 0,
    states: 1,
    untyped: 0,
    unmapped: [],
    missing: [],
    previewParams: [],
  })
  let release!: () => void
  const waiting = new Promise<void>((resolve) => {
    release = resolve
  })
  const mock = mockBackend({
    'fx/viewport/status': () => status,
    'fx/viewport/control': async () => {
      await waiting
      throw new ApiError({ code: 'Conflict', message: 'Previous effect', details: null })
    },
  })
  const player = new Playback(projectApi(708), 7)
  player.attach(picture(1))
  const seek = player.seek(0.1)
  await player.seek(0.2)
  await vi.waitFor(() => expect(mock.calls.some((call) => call.name === 'fx/viewport/control')).toBe(true))
  player.attach(picture(2))
  const refresh = player.refresh()
  release()
  await Promise.all([seek, refresh])
  expect(mock.calls.filter((call) => call.name === 'fx/viewport/control')).toHaveLength(1)
  expect(player.error).toBeUndefined()
  expect(player.status?.playing).toBe(true)
})

test('a good poll clears a status failure and keeps a failed control visible', async () => {
  const mock = mockBackend({
    'fx/viewport/status': () => {
      throw new ApiError({ code: 'Conflict', message: 'Reading', details: null })
    },
    'fx/viewport/control': () => {
      throw new ApiError({ code: 'Invalid', message: 'Control', details: null })
    },
  })
  const player = new Playback(projectApi(709), 7)
  await player.refresh()
  expect(player.error?.message).toBe('Reading')
  mock.use({ 'fx/viewport/status': () => status })
  await player.refresh()
  expect(player.error).toBeUndefined()
  await player.send({ kind: 'restart' })
  await player.refresh()
  expect(player.error?.message).toBe('Control')
})
