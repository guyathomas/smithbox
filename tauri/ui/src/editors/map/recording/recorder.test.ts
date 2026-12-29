import { expect, it, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError, projectApi } from '$lib/api'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { CameraMode, ClipInfo } from '../../../bindings/ed-preview/clips'
import Panel from './CameraRecordPanel.test.svelte'
import { Recorder } from './recorder.svelte'

const take = (key: string): ClipInfo => ({
  file: { key, revision: 'old' },
  name: 'Walk',
  mapId: 'm10',
  created: '2026-01-01T00:00:00Z',
  duration: 2,
  samples: 60,
  captureRate: 30,
  smoothedSeconds: 0,
})
const button = (name: string) => page.getByRole('button', { name, exact: true })

async function panel() {
  setTexts({
    MAP_CameraRecord_Play: 'Play',
    MAP_CameraRecord_Stop: 'Stop',
    MAP_CameraRecord_Stop_Playback: 'Stop playback',
    MAP_CameraRecord_Delete: 'Delete',
    MAP_CameraRecord_Delete_Confirm: 'Confirm deletion',
    MAP_CameraRecord_Capture_Rate: 'Rate',
    MAP_CameraRecord_Auto_Smooth: 'Smooth',
    MAP_CameraRecord_Smooth_Seconds: 'Seconds',
  })
  const recorder = new Recorder(projectApi(901), 8)
  let mode: CameraMode = 'Idle'
  const backend = mockBackend({
    'settings/get': () => ({
      MapEditor_CameraRecord_Capture_Rate: 30,
      MapEditor_CameraRecord_Auto_Smooth: true,
      MapEditor_CameraRecord_Smooth_Seconds: 0.25,
    }),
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
      sliceDistance: 2,
    }),
    'preview/clips/status': () => ({ mode, name: 'Walk', samples: 60, seconds: 0.1 }),
    'preview/clips/list': () => [take('Walk'), take('legacy:Walk.json')],
    'preview/clips/play': () => {
      mode = 'Playing'
      return true
    },
    'preview/clips/start': () => {
      mode = 'Recording'
      return null
    },
    'preview/clips/stop': () => {
      mode = 'Idle'
      return null
    },
    'preview/clips/remove': () => null,
  })
  await render(Panel, { recorder })
  await expect.element(button('Play').first()).toBeEnabled()
  return { recorder, backend }
}

it('tracks the exact clip and stops it before a confirmed deletion', async () => {
  const { recorder, backend } = await panel()
  await button('Play').last().click()
  await expect.element(button('Stop')).toBeEnabled()
  expect(recorder.isPlaying(take('Walk').file)).toBe(false)
  expect(recorder.isPlaying({ key: 'legacy:Walk.json', revision: 'other' })).toBe(false)
  await button('Stop').click()
  await vi.waitFor(() => expect(recorder.status.mode).toBe('Idle'))
  await button('Play').first().click()
  await expect.element(button('Stop')).toBeEnabled()
  await button('Delete').first().click()
  await button('Confirm deletion').click()
  await vi.waitFor(() => expect(backend.calls.some(({ name }) => name === 'preview/clips/remove')).toBe(true))
  expect(
    backend.calls
      .filter(({ name }) => ['preview/clips/stop', 'preview/clips/remove'].includes(name))
      .map(({ name, args }) => [name, args]),
  ).toEqual([
    ['preview/clips/stop', 8],
    ['preview/clips/stop', 8],
    ['preview/clips/remove', take('Walk').file],
  ])
})

it('leaves the clip where it is if stopping fails', async () => {
  const { recorder, backend } = await panel()
  await recorder.play(take('Walk'))
  backend.use({
    'preview/clips/stop': () => {
      throw new ApiError({ code: 'Conflict', message: 'Still playing', details: null })
    },
  })
  await button('Delete').first().click()
  await button('Confirm deletion').click()
  await vi.waitFor(() => expect(recorder.error?.message).toBe('Still playing'))
  expect(backend.calls.some(({ name }) => name === 'preview/clips/remove')).toBe(false)
  expect(recorder.isPlaying(take('Walk').file)).toBe(true)
})

it('holds capture and smoothing settings steady while recording', async () => {
  const { recorder } = await panel()
  const fields = [
    page.getByRole('textbox', { name: 'Rate' }),
    page.getByRole('checkbox', { name: 'Smooth' }),
    page.getByRole('textbox', { name: 'Seconds' }),
  ]
  recorder.setArmed(true)
  await recorder.toggle()
  for (const field of fields) await expect.element(field).toBeDisabled()
  await recorder.stop()
  for (const field of fields) await expect.element(field).toBeEnabled()
})
