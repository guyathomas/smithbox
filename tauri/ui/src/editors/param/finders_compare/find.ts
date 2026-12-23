/** Starts a search from elsewhere. */
import type { ProjectApi } from '$lib/api'
import { activeContext, openTool } from '$lib/shell'
import { keptOf } from './state.svelte'

/**
 * Shows the finder of field values and looks for a whole number, such as an ID (`SearchValue`). The target params and the
 * options stay as the user has set them, and the page shows them.
 */
export function findValue(api: ProjectApi, value: string) {
  const kept = keptOf(api)
  const form = kept.forms.FieldValues
  Object.assign(form, { text: value, range: false })
  kept.finder = 'FieldValues'
  openTool('param/data-finders')
  const args = { value, firstOnly: form.firstOnly, targets: [...form.targets] }
  void kept.searches.FieldValues.run((options) => api.startTask('param/find/value', args, options))
}

/** For the menu of a row. */
export function searchForReferences(id: string) {
  const api = activeContext()?.api
  if (api) findValue(api, id)
}
