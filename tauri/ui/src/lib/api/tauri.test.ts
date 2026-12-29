import { afterEach, expect, test, vi } from 'vitest'
import { tauriTransport } from './tauri'

afterEach(() => {
  vi.unstubAllGlobals()
})

test('desktop viewport opens share a document owner across event subscriptions', async () => {
  const invoke = vi.fn().mockResolvedValue(undefined)
  vi.stubGlobal('__TAURI_INTERNALS__', { invoke, transformCallback: () => 1 })
  const page = tauriTransport()
  const open = { name: 'map/viewport/open', project: 1, args: { view: 0 } }
  await page.call(open)
  const owner = invoke.mock.calls[0]![1].owner
  expect(owner).toHaveLength(2)
  expect(invoke.mock.calls[0]!.slice(0, 2)).toEqual(['call', { call: open, owner }])
  await page.listen(vi.fn(), vi.fn())
  await page.listen(vi.fn(), vi.fn())
  for (const index of [1, 2]) {
    expect(invoke.mock.calls[index]!.slice(0, 2)).toEqual(['events', expect.objectContaining({ owner })])
  }

  const edit = { name: 'viewport/release', project: 1, args: 7 }
  await page.call(edit)
  expect(invoke.mock.calls[3]!.slice(0, 2)).toEqual(['call', { call: edit }])
  await tauriTransport().call(open)
  expect(invoke.mock.calls[4]![1].owner).not.toEqual(owner)
})
