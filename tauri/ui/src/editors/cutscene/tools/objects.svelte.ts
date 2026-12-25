import { onEvent, type ProjectApi } from '$lib/api'
import { Job } from '$lib/shell'
import type { MapObjects } from '../../../bindings/ed-cutscene/ui'

/** The Map Editor can change the map with every step of a drag. */
const WAIT = 500

/** The parts and regions of the map behind the cutscene. Edits outside of `own` documents can be to the map. */
export function useMapObjects(api: ProjectApi, map: () => string | null, own: () => number[]) {
  const job = new Job<MapObjects>()
  let found = $state.raw<{ map: string; objects: MapObjects }>()

  function read(map: string) {
    void job.run((options) => {
      const task = api.startTask('cutscene/map/objects', { map }, options)
      void task.done.then((objects) => (found = { map, objects })).catch(() => {})
      return task
    })
  }
  $effect(() => {
    const now = map()
    if (now === null) return
    read(now)
    let timer: ReturnType<typeof setTimeout> | undefined
    const stop = onEvent('doc-changed', ({ project, docs }) => {
      if (project !== api.id || docs.every((doc) => own().includes(doc))) return
      clearTimeout(timer)
      timer = setTimeout(() => read(now), WAIT)
    })
    return () => {
      stop()
      clearTimeout(timer)
      job.cancel()
    }
  })
  return {
    job,
    get objects(): MapObjects | undefined {
      return found?.map === map() ? found?.objects : undefined
    },
  }
}
