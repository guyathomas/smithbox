import { describe, expect, it, vi } from 'vitest'
import type { ProjectApi } from '$lib/api'
import type { Maps } from '../../../bindings/ed-maptools/nav'
import { navigationFilter, openNavigationPanel } from './filter'

function setup() {
  const maps: Maps = {
    game: 'Nvm',
    maps: [],
    overlay: false,
    selected: 17,
    version: 2,
    stale: false,
    loading: false,
  }
  const call = vi.fn(async (_name: string, _args: { view: number }) => ({ ...maps }))
  const startTask = vi.fn((_name: string, args: { view: number; shown: boolean }) => {
    maps.overlay = args.shown
    maps.stale = false
    return { done: Promise.resolve() }
  })
  const api = { id: 7, call, startTask } as unknown as ProjectApi
  const current = { view: 3, viewport: 12 }
  const filter = navigationFilter(
    api,
    () => current.view,
    () => current.viewport,
  )
  return { maps, call, startTask, api, current, filter }
}

describe('navigation layer in the viewport', () => {
  it('shows, hides and updates the overlay without changing the raw mesh setting', async () => {
    const { filter, maps, startTask, current } = setup()
    expect((await filter.read())?.overlay).toBe(false)
    expect(startTask).not.toHaveBeenCalled()
    await filter.toggle(3, false)
    expect(startTask).toHaveBeenCalledWith('map/navigation/show', { view: 3, shown: true })
    expect((await filter.read())?.overlay).toBe(true)
    current.viewport++
    await filter.read()
    await filter.read()
    expect(startTask).toHaveBeenCalledTimes(2)
    maps.stale = true
    expect((await filter.read())?.stale).toBe(false)
    expect(startTask).toHaveBeenCalledTimes(3)
    await filter.toggle(3, true)
    expect(startTask).toHaveBeenLastCalledWith('map/navigation/show', { view: 3, shown: false })
  })

  it('holds a failed redraw for manual retry without looping on filter events', async () => {
    const { filter, maps, startTask } = setup()
    maps.overlay = true
    startTask.mockImplementationOnce(() => ({ done: Promise.reject(new Error('redraw failed')) }))
    await expect(filter.read()).rejects.toThrow('redraw failed')
    await expect(filter.read()).rejects.toThrow('redraw failed')
    expect(startTask).toHaveBeenCalledOnce()
    const refresh = vi.fn()
    filter.retry(refresh)
    expect(refresh).toHaveBeenCalledOnce()
    await filter.read()
    await filter.read()
    expect(startTask).toHaveBeenCalledTimes(2)
  })

  it('leaves active editing to the mounted panel and releases clicks on the last close', async () => {
    const { filter, maps, startTask, api, call } = setup()
    const first = openNavigationPanel(api, 3)
    const second = openNavigationPanel(api, 3)
    maps.overlay = true
    maps.stale = true
    first()
    await filter.read()
    expect(startTask).not.toHaveBeenCalled()
    expect(call).not.toHaveBeenCalledWith('map/navigation/leave', { view: 3 })
    second()
    expect(call).toHaveBeenCalledWith('map/navigation/leave', { view: 3 })
    await filter.read()
    expect(startTask).toHaveBeenCalledOnce()
  })

  it('does not apply an older view’s menu choice or refresh while a load is running', async () => {
    const { filter, maps, startTask, current } = setup()
    current.view = 4
    await filter.toggle(3, false)
    maps.overlay = true
    maps.loading = true
    maps.stale = true
    await filter.read()
    expect(startTask).not.toHaveBeenCalled()
  })
})
