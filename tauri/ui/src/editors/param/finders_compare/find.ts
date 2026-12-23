/** Starts a search from elsewhere. */
import type { ProjectApi } from '$lib/api'
import { activeContext, openTool } from '$lib/shell'
import { newForm } from './finders'
import { keptOf } from './state.svelte'

/** Shows the finder of field values and looks for a whole number, such as an ID, in every param (`SearchValue`). */
export function findValue(api: ProjectApi, value: string) {
  const kept = keptOf(api)
  const { showCommunityNames } = kept.forms.FieldValues
  // The form says what is searched for
  kept.forms.FieldValues = { ...newForm(), showCommunityNames, text: value }
  kept.finder = 'FieldValues'
  openTool('param/data-finders')
  void kept.searches.FieldValues.run((options) => api.startTask('param/find/value', { value }, options))
}

/** For the menu of a row. */
export function searchForReferences(id: string) {
  const api = activeContext()?.api
  if (api) findValue(api, id)
}
