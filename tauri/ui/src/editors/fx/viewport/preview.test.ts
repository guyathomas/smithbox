import { expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { FxStatus } from '../../../bindings/ed-fx/viewport'
import Panel from '../Panel.test.svelte'
import TestPreview from './TestPreview.svelte'
import { Playback } from './playback.svelte'
import { projectApi } from '$lib/api'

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
