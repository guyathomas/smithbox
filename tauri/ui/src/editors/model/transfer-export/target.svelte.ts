import { resource } from '$lib/api'
import { isOf, useModels } from '../ui/shared.svelte'

/** The model that the view shows. Call it while a component is made. */
export function useTarget() {
  const { api, view } = useModels()
  return resource(() => api.call('model/transfer/target', { view: view.view }), {
    outdated: (event) => isOf(event, api.id, view.view) || (event.kind === 'doc-changed' && event.project === api.id),
  })
}
