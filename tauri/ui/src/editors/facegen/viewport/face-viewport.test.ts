import { expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { projectApi } from '$lib/api'
import { mockBackend } from '$lib/api/mock'
import Panel from '../Panel.test.svelte'
import { Preview, redraw } from './preview.svelte'
import TestPreview from './TestPreview.svelte'
import type { FacePicture } from '../../../bindings/ed-facegen/viewport'

test('the face preset and turntable belong to the viewport while the body and shape apply to every face', async () => {
  const mock = mockBackend({
    'facegen/viewport/camera': () => ({ playing: false, speed: 20 }),
    'facegen/viewport/control': ({ action }) => ({ playing: action.kind === 'Spin' && action.playing, speed: 20 }),
    'settings/get': () => ({ FaceGenEditor_Body: 0, FaceGenEditor_Apply_Shape: true }),
    'settings/set': () => null,
    'preview/wardrobe/options': () => ({ rows: [], slots: [[], [], [], [], [], []] }),
  })
  const sent = (name: string) => mock.calls.filter((c) => c.name === name).map((c) => c.args)
  await render(Panel, { of: TestPreview, project: 808 })
  await page.getByRole('button', { name: 'FACEGEN_Menu_Frame_Body' }).click()
  await page.getByRole('button', { name: 'FACEGEN_Camera_Profile' }).click()
  await page.getByRole('checkbox', { name: 'FACEGEN_Camera_Turntable' }).click()
  await expect.element(page.getByRole('checkbox', { name: 'FACEGEN_Camera_Turntable' })).toBeChecked()
  expect(sent('facegen/viewport/control')).toEqual([
    { viewport: 41, action: { kind: 'FrameBody' } },
    { viewport: 41, action: { kind: 'Angle', angle: 'Profile' } },
    { viewport: 41, action: { kind: 'Spin', playing: true } },
  ])
  await page.getByRole('radio', { name: 'FACEGEN_Menu_Body_Female' }).click()
  await page.getByRole('checkbox', { name: 'FACEGEN_Menu_Apply_Shape' }).click()
  expect(sent('settings/set')).toEqual([
    { values: { FaceGenEditor_Body: 2 } },
    { values: { FaceGenEditor_Apply_Shape: false } },
  ])
  await expect.element(page.getByText('fg_a_0100 ‹Face›')).toBeInTheDocument()
  await expect.element(page.getByText('FACEGEN_CharacterPreview_Sex_Note')).toBeInTheDocument()
})

test('a late camera read cannot reset a speed just edited', async () => {
  let release!: () => void
  const wait = new Promise<void>((resolve) => {
    release = resolve
  })
  const mock = mockBackend({
    'facegen/viewport/camera': async () => {
      await wait
      return { speed: 20, playing: false }
    },
    'facegen/viewport/control': () => ({ speed: 80, playing: true }),
  })
  const preview = new Preview(projectApi(809), 17)
  const late = preview.send()
  await vi.waitFor(() => expect(mock.calls).toHaveLength(1))
  const first = preview.send({ kind: 'Speed', speed: 80 })
  release()
  await Promise.all([first, late])
  expect(preview.camera).toEqual({ speed: 80, playing: true })
})

test('morph updates reuse loaded parts, geometry changes and texture options reload the pool', () => {
  const refresh = redraw(4)
  const last = { docs: [11, 14] } as FacePicture
  const changed = (keys: string[]) => refresh({ kind: 'settings-changed', keys }, last)
  expect(changed(['FaceGenEditor_Apply_Shape'])).toBe(true)
  expect(changed(['Viewport_Enable_Model_Masks'])).toBe('reload')
  expect(changed(['Viewport_Enable_Texturing'])).toBe('reload')
  expect(changed([])).toBe('reload')
  expect(changed(['ProjectileEditor_Loop'])).toBe(false)
})
