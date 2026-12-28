import { expect, it, vi } from 'vitest'
import { Opacity } from './opacity'

const app = vi.hoisted(() => ({ call: vi.fn() }))
vi.mock('$lib/api', () => ({ callApp: app.call }))
vi.mock('$lib/shell', () => ({ report: vi.fn() }))

it('remembers an opacity edit queued just ahead of two Mesh toggles', async () => {
  const writes: number[] = []
  let value = 1
  const key = 'Interface_AnimationEditor_Mesh_Opacity'
  app.call.mockImplementation(async (name, args) => {
    await Promise.resolve()
    if (name === 'settings/get') return { [key]: value }
    writes.push((value = args.values[key]))
  })
  const mesh = new Opacity()
  await Promise.all([mesh.change(0.55), mesh.change(), mesh.change()])
  expect(writes).toEqual([0.55, 0, 0.55])
  value = 0.25
  await Promise.all([mesh.change(), mesh.change()])
  expect(writes.slice(-2)).toEqual([0, 0.25])
})
