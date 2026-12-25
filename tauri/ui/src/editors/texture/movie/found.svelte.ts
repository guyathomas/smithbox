import { resource, useProject, type ProjectApi } from '$lib/api'
import type { MovieImage } from '../../../bindings/ed-texture/movies'
import { useImagesVersion } from './shared.svelte'

/**
 * Where images are by their names: null for one that there isn't, and undefined while that isn't known. `exact` is without the
 * user's substitutes. Call it while the component is made.
 */
export function useFound(names: () => readonly string[], exact = false) {
  const api: ProjectApi = useProject()
  const version = useImagesVersion()
  // The same names again aren't another question
  const wanted = $derived(names().join('\n'))
  const answer = resource(
    async () => {
      const list = wanted ? wanted.split('\n') : []
      // Another one is another question
      if (version() === undefined || !list.length) return new Map<string, MovieImage | null>()
      const found = await api.startTask('texture/movie/images', { names: list, exact }).done
      return new Map(list.map((name, index) => [name, found[index] ?? null]))
    },
    { outdated: () => false },
  )
  return {
    get: (name: string) => answer.value?.get(name),
    get error() {
      return answer.error
    },
  }
}
