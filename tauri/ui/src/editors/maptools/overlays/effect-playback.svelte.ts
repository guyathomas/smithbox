import { ApiError, type ProjectApi } from '$lib/api'
import type { LiveSettings } from '$lib/settings'

/** Camera motion can bring emitters into range without a document event.
 * The next scan only starts after the previous worker has finished. */
export function mountEffects(
  api: ProjectApi,
  view: () => number,
  target: () => number | undefined,
  settings: LiveSettings,
) {
  const viewport = $derived(target())
  const enabled = $derived(settings.value?.MapEditor_Display_Effects)
  let reload = $state(0)
  let error = $state.raw<ApiError>()
  $effect(() => {
    const index = view()
    const id = viewport
    const active = enabled
    const version = reload
    if (id === undefined || active === undefined) return

    let stopped = false
    let timer: ReturnType<typeof setTimeout> | undefined
    let cancel: (() => Promise<void>) | undefined
    async function scan(viewport: number, force: boolean) {
      const task = api.startTask('map/effects/refresh', { view: index, viewport, reload: force })
      cancel = () => task.cancel()
      try {
        await task.done
        if (stopped) return
        error = undefined
        if (active) timer = setTimeout(() => void scan(viewport, false), 250)
      } catch (e) {
        if (!stopped) error = ApiError.from(e)
      } finally {
        cancel = undefined
      }
    }
    void scan(id, version > 0)
    return () => {
      stopped = true
      clearTimeout(timer)
      void cancel?.().catch(() => {})
    }
  })
  return {
    get error() {
      return error
    },
    refresh() {
      reload++
    },
  }
}
