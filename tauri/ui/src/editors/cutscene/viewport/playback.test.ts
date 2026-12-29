import { expect, test, vi } from 'vitest'
import type { CutsceneOverlay, Pose } from '../../../bindings/ed-cutscene/viewport'
import { Clock } from '../ui/shared.svelte'
import { drive } from '../ui/player.svelte'
import { Frames, invalidation } from './live.svelte'
import { bones, status } from './status'

test('the viewport and timeline share a clock and advance each cut only once', () => {
  const frame = new Map<number, FrameRequestCallback>()
  let id = 0
  vi.stubGlobal('requestAnimationFrame', (run: FrameRequestCallback) => {
    frame.set(++id, run)
    return id
  })
  vi.stubGlobal('cancelAnimationFrame', (ticket: number) => frame.delete(ticket))
  try {
    const clock = new Clock()
    clock.show({ id: 1, frames: 4, framerate: 30 }, 3)
    clock.playing = true
    const next = vi.fn(async () => {})
    const settings = () => ({ loop: false, through: true, speed: 1 })
    const timeline = drive(clock, { settings, next })
    const viewport = drive(clock, { settings, next })
    expect(frame.size).toBe(1)
    function step(ms: number) {
      const run = frame.get(id)!
      frame.delete(id)
      run(ms)
    }
    const now = performance.now()
    step(now + 200)
    expect(next).toHaveBeenCalledOnce()
    expect(clock.at).toBe(3)
    timeline()
    step(now + 300)
    expect(next).toHaveBeenCalledOnce()
    clock.show({ id: 2, frames: 12, framerate: 30 }, 3)
    step(now + 400)
    expect(clock.at).toBeCloseTo(3)
    clock.show({ id: 2, frames: 12, framerate: 30 }, 4)
    expect(clock.at).toBe(0)
    viewport()
    expect(frame.size).toBe(0)
  } finally {
    vi.unstubAllGlobals()
  }
})

const pose = (frame: number, playing = false): Pose => ({ viewport: 4, ticket: 22, cut: 7, scale: 1, playing, frame })
const at = (frame: number, ticket = 22): CutsceneOverlay => ({
  frame,
  ticket,
  through: false,
  camera: 'cam',
  subtitles: ['one'],
  fade: null,
  warning: null,
  effects: null,
})

test('native playback corrections coalesce while seeking and discard the released scene', async () => {
  const pending: Array<() => void> = []
  const sent: Pose[] = []
  const send = (p: Pose) =>
    new Promise<void>((resolve) => {
      sent.push(p)
      pending.push(resolve)
    })
  const sample = vi.fn(async () => at(6))
  const show = vi.fn()
  const fail = vi.fn()
  const frames = new Frames(send, sample, show, fail)
  frames.push(pose(0, true), 0)
  frames.push(pose(1, true), 34)
  expect(sent.map((s) => s.frame)).toEqual([0])
  frames.push(pose(7, true), 201)
  pending.shift()!()
  await vi.waitFor(() => expect(sent.map((s) => s.frame)).toEqual([0, 7]))
  frames.push(pose(3), 202)
  frames.push(pose(6), 203)
  expect(sent.map((s) => s.frame)).toEqual([0, 7])
  pending.shift()!()
  await vi.waitFor(() => expect(sent.map((s) => s.frame)).toEqual([0, 7, 6]))
  frames.close()
  pending.shift()!()
  frames.push(pose(9), 509)
  await Promise.resolve()
  expect(sent).toHaveLength(3)
  expect(sample).not.toHaveBeenCalled()
  expect(show).not.toHaveBeenCalled()
  expect(fail).not.toHaveBeenCalled()
})

test('late overlays cannot replace a newer cut and an idle seek samples its presented pose', async () => {
  const next = vi.fn().mockResolvedValueOnce(at(2, 21)).mockResolvedValueOnce(at(2)).mockResolvedValueOnce(at(6))
  const show = vi.fn()
  const frames = new Frames(async () => {}, next, show, vi.fn())
  try {
    frames.push(pose(2))
    await vi.waitFor(() => expect(next).toHaveBeenCalledTimes(1))
    expect(show).not.toHaveBeenCalled()
    frames.push(pose(6))
    await vi.waitFor(() => expect(show).toHaveBeenLastCalledWith(at(6)))
  } finally {
    frames.close()
  }
})

test('hiding a dock sends one stop and resumes at the current timeline frame', async () => {
  vi.useFakeTimers()
  const sent: Pose[] = []
  const read = vi.fn(async () => at(15))
  const frames = new Frames(
    async (p) => {
      sent.push(p)
    },
    read,
    vi.fn(),
    vi.fn(),
  )
  try {
    frames.push(pose(2, true), 0)
    frames.push(pose(3, true), 10, false)
    frames.push(pose(5, true), 50, false)
    await vi.advanceTimersByTimeAsync(500)
    expect(sent).toEqual([pose(2, true), pose(3, false)])
    expect(read).not.toHaveBeenCalled()
    frames.push(pose(15, true), 600)
    await vi.advanceTimersByTimeAsync(17)
    expect(sent.at(-1)).toEqual(pose(15, true))
    expect(read).toHaveBeenCalledOnce()
  } finally {
    frames.close()
    vi.useRealTimers()
  }
})

test('view invalidation is local, and a file or texture change reloads resources', () => {
  const changes = invalidation(9, () => 1)
  const selection = { kind: 'view-changed', project: 9, editor: 'cutscene', view: 1, change: 'Selection' } as const
  expect(changes(selection)).toBe(true)
  expect(changes({ ...selection, view: 2 })).toBe(false)
  expect(changes({ ...selection, project: 4 })).toBe(false)
  expect(changes({ kind: 'settings-changed', keys: ['CutsceneEditor_Look_Through_Camera'] })).toBe(true)
  expect(changes({ kind: 'settings-changed', keys: ['FxEditor_Viewport_Display_Lights'] })).toBe(true)
  expect(changes({ kind: 'settings-changed', keys: ['Viewport_Enable_Texturing'] })).toBe('reload')
  expect(changes({ kind: 'settings-changed', keys: ['ParamEditor_Row_Height'] })).toBe(false)
  expect(
    changes({ kind: 'doc-changed', project: 9, cause: { kind: 'Replace' }, version: 7, ids: 'All', docs: [12] }),
  ).toBe(true)
})

test('actor diagnostics retain skeleton and mapped node counts or the exact load error', () => {
  const state = { Loaded: { mapped: 6, nodes: 14 } }
  expect(status(state)).toBe('Loaded')
  expect(bones(9, state)).toBe('9 (6/14)')
  expect(bones(null, 'NoSkeleton')).toBe('-')
  expect(status({ Failed: 'file missing' })).toBe('file missing')
})
