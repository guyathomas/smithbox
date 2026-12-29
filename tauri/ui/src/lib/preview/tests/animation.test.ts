import { expect, it, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError, projectApi } from '$lib/api'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import AnimationPanel from '../AnimationPanel.svelte'
import { Transport } from '../animation.svelte'

async function panel() {
  setTexts({
    PREVIEW_Animation_Loading: 'Reading animations',
    PREVIEW_Animation_StopAll: 'Stop all',
    PREVIEW_Animation_Unreadable: 'Unreadable',
  })
  const api = projectApi(917)
  const player = new Transport(api, 4)
  const animation = { name: 'a000_003000', id: 3000 }
  const backend = mockBackend({
    'preview/animation/status': () => ({ supported: true, target: 9, model: 'c2041', active: [] }),
    'preview/animation/list': () => ({ source: 'c2000', animations: [animation] }),
    'preview/animation/stop-all': () => null,
  })
  await player.refresh()
  await render(AnimationPanel, { player })
  const clip = page.getByRole('button', { name: /a000_003000/ })
  await expect.element(clip).toBeInTheDocument()
  return { api, player, backend, animation, clip }
}

it('can retry a failed first status request before an animation or model is available', async () => {
  setTexts({ EDITOR_Fault_Retry: 'Retry' })
  const player = new Transport(projectApi(918), 4)
  const backend = mockBackend({
    'preview/animation/status': () => {
      throw new ApiError({ code: 'Conflict', message: 'Preview unavailable', details: null })
    },
  })
  await player.refresh()
  await render(AnimationPanel, { player })
  await expect.element(page.getByText('Preview unavailable')).toBeInTheDocument()
  backend.use({
    'preview/animation/status': () => ({ supported: true, target: 3, model: 'c0000', active: [] }),
    'preview/animation/list': () => ({ source: 'c0000', animations: [{ id: 1, name: 'a000_000001' }] }),
  })
  await page.getByRole('button', { name: 'Retry' }).click()
  await expect.element(page.getByRole('button', { name: /a000_000001/ })).toBeInTheDocument()
  await expect.element(page.getByText('Preview unavailable')).not.toBeInTheDocument()
  expect(player.error).toBeUndefined()
})

it('uses the decoder flag for unreadable clips and fetches a fresh catalog after stopping', async () => {
  const { player, backend, animation, clip } = await panel()
  backend.use({
    'preview/animation/play': () => {
      throw new ApiError({ code: 'Conflict', message: 'Replaced', details: null })
    },
  })
  await clip.click()
  await vi.waitFor(() => expect(player.error?.code).toBe('Conflict'))
  await expect.element(clip).toBeEnabled()
  await expect.element(clip).toHaveTextContent('a000_003000')

  let unreadable = false
  backend.use({
    'preview/animation/play': () => {
      unreadable = true
      throw new ApiError({ code: 'Invalid', message: 'Decode failed', details: null })
    },
    'preview/animation/list': () => ({ source: 'c2000', animations: [{ ...animation, unreadable }] }),
    'preview/animation/stop-all': () => {
      unreadable = false
      return null
    },
  })
  await clip.click()
  await expect.element(clip).toHaveTextContent('a000_003000 Unreadable')
  await page.getByRole('button', { name: 'Stop all' }).click()
  await expect.element(clip).toBeEnabled()
  await expect.element(clip).toHaveTextContent('a000_003000')
  expect(player.error).toBeUndefined()
  expect(unreadable).toBe(false)
})

it('can stop both pending clicks and map poses before the first animation becomes active', async () => {
  const { api, player, backend, clip } = await panel()
  backend.use({
    'map/viewport/poses': () => new Promise<number>(() => {}),
    'preview/animation/play': () => new Promise<null>(() => {}),
  })
  const batch = player.start(api.startTask('map/viewport/poses', { viewport: 4, scope: 'Characters', hold: false }))
  await expect.element(clip).toBeEnabled()
  const play = player.play(9, 0, true)
  await expect.element(clip).toBeDisabled()
  await page.getByRole('button', { name: 'Stop all' }).click()
  await Promise.all([batch, play])
  await expect.element(clip).toBeEnabled()
  expect(player.error).toBeUndefined()
  expect(player.active).toBe(0)
  expect(player.batch).toBe(false)
  expect(backend.calls.filter(({ name }) => name === 'preview/animation/stop-all')).toHaveLength(1)
})

it('stopping an individual clip keeps an unrelated map batch running', async () => {
  const { api, player, backend } = await panel()
  let complete!: (count: number) => void
  backend.use({
    'map/viewport/poses': () =>
      new Promise<number>((resolve) => {
        complete = resolve
      }),
    'preview/animation/play': () => new Promise<null>(() => {}),
    'preview/animation/control': () => null,
  })
  const batch = player.start(api.startTask('map/viewport/poses', { viewport: 4, scope: 'Assets', hold: false }))
  const play = player.play(9, 0, true)
  await player.control(9, { kind: 'stop' })
  await play
  expect(player.error).toBeUndefined()
  expect(player.busy).toBe(false)
  expect(player.batch).toBe(true)
  complete(2)
  await batch
  expect(player.batch).toBe(false)
})

it('reflects failed decodes that a map batch skips', async () => {
  const { api, player, backend, animation, clip } = await panel()
  backend.use({
    'map/viewport/poses': () => 0,
    'preview/animation/list': () => ({ source: 'c2000', animations: [{ ...animation, unreadable: true }] }),
  })
  await player.start(api.startTask('map/viewport/poses', { viewport: 4, scope: 'Characters', hold: false }))
  await expect.element(clip).toHaveTextContent('a000_003000 Unreadable')
  expect(player.error).toBeUndefined()
})
