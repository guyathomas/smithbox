import type { ProjectApi } from '$lib/api'

// A mounted panel refreshes its own data after edits. While closed, the viewport
// keeps the visible layer up to date without taking over the user's clicks.
const panels = new Map<string, number>()
const key = (api: ProjectApi, view: number) => `${api.id}/${view}`

export function openNavigationPanel(api: ProjectApi, view: number) {
  const id = key(api, view)
  panels.set(id, (panels.get(id) ?? 0) + 1)
  return () => {
    const left = (panels.get(id) ?? 1) - 1
    if (left) {
      panels.set(id, left)
      return
    }
    panels.delete(id)
    void api.call('map/navigation/leave', { view }).catch(() => {})
  }
}

export function navigationFilter(api: ProjectApi, view: () => number, viewport: () => number | undefined) {
  let attached: number | undefined
  let changing = false
  let failed: { signature: string; error: unknown } | undefined
  const show = async (id: number, shown: boolean) => {
    if (changing) return
    changing = true
    try {
      await api.startTask('map/navigation/show', { view: id, shown }).done
    } finally {
      changing = false
    }
  }
  return {
    async read() {
      const id = view()
      const stage = viewport()
      if (stage === undefined) return
      const maps = await api.call('map/navigation/maps', { view: id })
      if (id !== view() || stage !== viewport()) return
      const remounted = attached !== stage
      const redraw = maps.stale ? !panels.has(key(api, id)) : remounted
      if (maps.overlay && !maps.loading && !changing && redraw) {
        // A failed load emits a filter change when it releases its request.
        // Keep the error visible without starting the same load again on that event.
        const signature = `${id}/${stage}/${maps.version}`
        if (failed?.signature === signature) throw failed.error
        try {
          await show(id, true)
          failed = undefined
        } catch (error) {
          failed = { signature, error }
          throw error
        }
        if (id !== view() || stage !== viewport()) return
        attached = stage
        return api.call('map/navigation/maps', { view: id })
      }
      if (!maps.loading && !changing) attached = stage
      return maps
    },
    retry(refresh: () => void) {
      failed = undefined
      refresh()
    },
    get busy() {
      return changing
    },
    async toggle(id: number, shown: boolean) {
      if (id === view()) await show(id, !shown)
    },
  }
}
