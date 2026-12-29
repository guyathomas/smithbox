import { expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { Pose } from '../../../bindings/ed-animation/viewport'
import Panel from '../../hkx/Panel.test.svelte'
import { Clock, drive } from '../ui/player.svelte'
import { invalidation, Poses } from './playback.svelte'
import Configuration from './Configuration.svelte'

test('the two panels share one frame driver and either can outlive the other', () => {
  const scheduled = new Map<number, FrameRequestCallback>()
  let request = 0
  vi.stubGlobal('requestAnimationFrame', (run: FrameRequestCallback) => {
    scheduled.set(++request, run)
    return request
  })
  vi.stubGlobal('cancelAnimationFrame', (id: number) => scheduled.delete(id))
  try {
    const clock = new Clock()
    clock.show(1, 240, 1 / 30)
    clock.playing = true
    const run = vi.spyOn(clock, 'run')
    const timeline = drive(clock)
    const viewport = drive(clock)
    expect(scheduled.size).toBe(1)
    const next = scheduled.get(1)!
    scheduled.clear()
    next(performance.now() + 100)
    expect(run).toHaveBeenCalledTimes(1)
    expect(scheduled.size).toBe(1)
    timeline()
    expect(scheduled.size).toBe(1)
    viewport()
    expect(scheduled.size).toBe(0)
  } finally {
    vi.unstubAllGlobals()
  }
})

test('a slow pose sends the most recent tick next and discards any lingering work on release', async () => {
  const sent: Pose[] = []
  const replies: ((v: void) => void)[] = []
  const failed = vi.fn()
  const queue = new Poses(
    (args) =>
      new Promise<void>((ok) => {
        sent.push(args)
        replies.push(ok)
      }),
    failed,
  )
  const frame = (at: number, ticket = 1) => queue.push({ at, ticket, scale: 1, viewport: 3, clip: 2 })
  frame(0)
  frame(1)
  frame(2)
  frame(12, 2)
  expect(sent.map((s) => s.at)).toEqual([0])
  replies[0]!()
  await vi.waitFor(() =>
    expect(sent.map((s) => [s.at, s.ticket])).toEqual([
      [0, 1],
      [12, 2],
    ]),
  )
  frame(13, 2)
  queue.close()
  replies[1]!()
  await Promise.resolve()
  frame(14, 2)
  expect(sent).toHaveLength(2)
  expect(failed).not.toHaveBeenCalled()
})

test('a bone change refreshes just its editor while shaders require full reload', () => {
  const check = invalidation(15)
  const selection = { kind: 'view-changed', editor: 'animation', project: 15, view: 1, change: 'Selection' } as const
  expect(check(selection)).toBe(true)
  expect(check({ ...selection, view: 0 })).toBe(true)
  expect(check({ ...selection, project: 50 })).toBe(false)
  expect(check({ ...selection, editor: 'tae' })).toBe(false)
  expect(check({ kind: 'settings-changed', keys: ['GFX_Rendering_Mode'] })).toBe('reload')
  expect(check({ kind: 'settings-changed', keys: ['Interface_AnimationEditor_Skeleton'] })).toBe(true)
  expect(
    check({ kind: 'doc-changed', project: 15, docs: [22], version: 2, cause: { kind: 'Replace' }, ids: 'All' }),
  ).toBe(true)
})

test('configuration honours skeleton-dependent controls and compares the selected source', async () => {
  setTexts({
    ANIM_Menu_Show_Skeleton: 'Show skeleton',
    ANIM_Viewport_Show_Joints: 'Show joints',
    ANIM_Compare_Needs_Skeleton: 'Needs a skeleton',
  })
  let skeleton = false
  const backend = mockBackend({
    'settings/get': () => ({ Interface_AnimationEditor_Skeleton: skeleton, Interface_AnimationEditor_Compare: 2 }),
    'settings/set': ({ values }) => {
      skeleton = !!values.Interface_AnimationEditor_Skeleton
      return null
    },
  })
  await render(Panel, { of: Configuration, panel: 'animation/configuration', project: 9428 })
  await expect.element(page.getByText('Needs a skeleton')).toBeInTheDocument()
  const joints = page.getByRole('checkbox', { name: 'Show joints' })
  await expect.element(joints).toBeDisabled()
  await page.getByRole('checkbox', { name: 'Show skeleton' }).click()
  await vi.waitFor(() => expect(skeleton).toBe(true))
  backend.emit({ kind: 'settings-changed', keys: ['Interface_AnimationEditor_Skeleton'] })
  await expect.element(joints).toBeEnabled()
})
