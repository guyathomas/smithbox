import { SvelteMap } from 'svelte/reactivity'
import { useProject } from '$lib/api'
import { useView } from '$lib/shell'
import type { ViewportId } from '../../../bindings/sb-render/presenter'

/** The tools follow their editor's active view. A late disposal can't remove a replacement. */
const mounted = new SvelteMap<string, ViewportId>()

export function useViewport() {
  const project = useProject()
  const view = useView()
  const key = () => `${project.id}/${view.editor}/${view.view}`
  return {
    get id() {
      return mounted.get(key())
    },
    bind(read: () => ViewportId | undefined) {
      $effect(() => {
        const id = read()
        if (id === undefined) return
        const name = key()
        mounted.set(name, id)
        return () => {
          if (mounted.get(name) === id) mounted.delete(name)
        }
      })
    },
  }
}
