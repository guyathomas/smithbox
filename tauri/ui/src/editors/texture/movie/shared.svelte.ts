import { resource, useProject } from '$lib/api'
import { useView } from '$lib/shell'
import type { MovieEdit } from '../../../bindings/ed-texture/movies'
import { isChanged, isOf, run, sharedOf } from '../ui/shared.svelte'
import type { SceneNode } from './scene'

/** Whether a view shows a movie, and which. Call it while the component is made. */
export function useMovieState() {
  const api = useProject()
  const view = useView()
  return resource(() => api.call('texture/movie/state', { view: view.view }), {
    outdated: (event) => isOf(event, api.id, view.view),
  })
}

/** What each panel of a movie needs. Call it while the component is made. */
export function useMovie() {
  const api = useProject()
  const view = useView()
  const shared = sharedOf(api.id)
  const look = shared.movieLookOf(view.view)
  const state = useMovieState()
  const doc = $derived(state.value?.doc ?? undefined)
  $effect.pre(() => {
    if (doc !== undefined) look.show(doc)
  })
  const answer = resource(
    async () => {
      const [movie, frames] = [doc, look.frames]
      return movie === undefined ? undefined : { movie, scene: await look.sceneOf(api, movie, frames) }
    },
    { outdated: (event, value) => isChanged(event, api.id, value ? [value.movie] : []) },
  )
  const scene = $derived(answer.value && answer.value.movie === doc ? answer.value.scene : undefined)
  const selected = $derived(look.selected === undefined ? undefined : scene?.byKey.get(look.selected))

  /** Changes an instance or the character that it shows. Null when that made no difference. */
  const edit = (node: Pick<SceneNode, 'path'>, edit: MovieEdit) =>
    api.call('texture/movie/edit', { view: view.view, movie: doc!, frames: look.frames, instance: node.path, edit })

  return {
    api,
    view,
    shared,
    look,
    state,
    answer,
    edit,
    get doc() {
      return doc
    },
    get scene() {
      return scene
    },
    get selected() {
      return selected
    },
  }
}
export type Movie = ReturnType<typeof useMovie>

/** Another value means that the images can be others. Call it while the component is made. */
export function useImagesVersion() {
  const api = useProject()
  const view = useView()
  const version = resource(() => api.call('texture/movie/images/version'), {
    outdated: (event) => isOf(event, api.id, view.view) || (event.kind === 'doc-changed' && event.project === api.id),
  })
  return () => version.value
}

export const reloadImages = (movie: Pick<Movie, 'api'>) => run(movie.api.call('texture/movie/images/reload'))
