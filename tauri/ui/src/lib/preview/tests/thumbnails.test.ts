import { expect, it, vi } from 'vitest'
import { ApiError } from '$lib/api'
import type { ModelPreviewEntry } from '../../../bindings/sb-render/viewport_ui'
import { nearby, thumbnailKey, Thumbnails } from '../thumbnails'

it('prioritizes the visible rows then both sides of the range', () => {
  const entries = Array.from({ length: 200 }, (_, i) => i)
  const selected = nearby(entries, 65, 70)
  expect(selected.slice(0, 11)).toEqual([65, 66, 67, 68, 69, 70, 64, 71, 63, 72, 62])
  expect(selected.length).toBe(105)
  expect(nearby(entries, 0, 0)).toEqual([])
  expect(nearby(entries, 199, 210).slice(0, 3)).toEqual([199, 198, 197])
})

const part = (mapId: string): ModelPreviewEntry => ({ id: 'm0000', kind: 'MapPiece', mapId })
const a = part('m10')
const b = part('m11')
const c = part('m12')

function setup() {
  function task() {
    let complete!: (bytes: ArrayBuffer) => void
    let fail!: (reason: ApiError) => void
    const done = new Promise<ArrayBuffer>((resolve, reject) => {
      complete = resolve
      fail = reject
    })
    const cancel = vi.fn(async () => {})
    return { done, cancel, complete, fail }
  }
  const tasks: ReturnType<typeof task>[] = []
  const load = vi.fn((_entry: ModelPreviewEntry) => {
    const next = task()
    tasks.push(next)
    return next
  })
  const files = { create: vi.fn(() => 'blob:picture'), revoke: vi.fn() }
  const onerror = vi.fn()
  const queue = new Thumbnails(load, onerror, files)
  return { queue, load, files, onerror, tasks }
}

it('keeps identical stems of two maps distinct and releases superseded URLs', async () => {
  expect(thumbnailKey(a)).not.toBe(thumbnailKey(b))
  expect(thumbnailKey(a)).toBe(thumbnailKey({ ...part('M10'), id: 'M0000' }))
  const { queue, load, files, tasks } = setup()
  queue.show([a, b])
  expect(load).toHaveBeenCalledTimes(1)
  queue.show([c, b])
  expect(tasks[0]!.cancel).toHaveBeenCalledOnce()
  tasks[0]!.complete(new ArrayBuffer(10))
  await vi.waitFor(() => expect(load).toHaveBeenCalledTimes(2))
  expect(files.create).not.toHaveBeenCalled()
  tasks[1]!.complete(new ArrayBuffer(12))
  await vi.waitFor(() => expect(queue.get(c)).toBe('blob:picture'))
  queue.show([b])
  expect(files.revoke).toHaveBeenCalledWith('blob:picture')
  tasks[2]!.complete(new ArrayBuffer(0))
  await vi.waitFor(() => expect(queue.get(b)).toBeNull())
  queue.dispose()
  expect(queue.get(b)).toBeUndefined()
})

it('ignores stale results even when a cancelled entry is already back in view', async () => {
  const { queue, load, tasks, files, onerror } = setup()
  queue.show([a])
  queue.show([])
  queue.show([b])
  queue.show([a])
  expect(tasks[0]!.cancel).toHaveBeenCalledOnce()
  tasks[0]!.complete(new ArrayBuffer(10))
  await vi.waitFor(() => expect(load).toHaveBeenCalledTimes(2))
  expect(load).toHaveBeenLastCalledWith(a)
  expect(files.create).not.toHaveBeenCalled()
  queue.show([b])
  tasks[1]!.fail(new ApiError({ code: 'Cancelled', message: 'Stopped', details: null }))
  await vi.waitFor(() => expect(load).toHaveBeenCalledTimes(3))
  expect(load).toHaveBeenLastCalledWith(b)
  expect(onerror).not.toHaveBeenCalled()
  queue.dispose()
  expect(tasks[2]!.cancel).toHaveBeenCalledOnce()
  tasks[2]!.complete(new ArrayBuffer(12))
  await tasks[2]!.done
  expect(files.create).not.toHaveBeenCalled()
})

it.each(['Cancelled', 'Unsupported'] as const)(
  'pauses after %s until the user retries the current range',
  async (code) => {
    const { queue, tasks, load, onerror } = setup()
    queue.show([a, b])
    const error = new ApiError({ code, message: 'Stopped', details: null })
    tasks[0]!.fail(error)
    await vi.waitFor(() => expect(onerror).toHaveBeenCalledWith(error))
    queue.show([c])
    expect(load).toHaveBeenCalledOnce()
    expect(queue.get(a)).toBeUndefined()
    queue.retry()
    expect(onerror).toHaveBeenLastCalledWith(undefined)
    expect(load).toHaveBeenLastCalledWith(c)
    tasks[1]!.complete(new ArrayBuffer(10))
    await vi.waitFor(() => expect(queue.get(c)).toBe('blob:picture'))
    queue.dispose()
  },
)
