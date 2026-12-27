import type { ProjectApi } from '$lib/api'
import { openTool } from '$lib/shell'
import { formsOf, type MassEditForm, type SearchForm } from './state.svelte'

/** Finds what the inputs of Mass Edit say. */
export const startFind = (api: ProjectApi, view: number, form: MassEditForm) => {
  const { scope, filter } = form
  return form.job.run((options) => api.startTask('map/mass-edit/find', { view, scope, filter }, options))
}

/** Starts a search. */
export const startSearch = (api: ProjectApi, view: number, form: SearchForm) => {
  const { mode, scope, query } = form
  return form.job.run((options) => api.startTask('map/search/run', { view, mode, scope, query }, options))
}

/** Looks for the objects that have a value like this one in the field (`TargetFieldValue`). */
export async function searchValue(api: ProjectApi, view: number, field: string, value: string) {
  const forms = formsOf(api.id, view)
  const form = forms.searches.Local
  // Without a map that is shown there may be loaded ones
  if (await api.call('map/query/unavailable', { view, scope: form.scope })) form.scope = 'LoadedMaps'
  form.condition = { field, comparison: 'Equals', value, value2: '' }
  forms.mode = 'Local'
  openTool('map/search')
  await startSearch(api, view, form)
}

/** Puts a field into the search of all maps, for the user to go on (`TargetField`). */
export function searchField(project: number, view: number, field: string) {
  const forms = formsOf(project, view)
  forms.searches.Global.condition.field = field
  forms.mode = 'Global'
  openTool('map/search')
}

/** Adds maps to those that the search of all maps is for (`TargetMap`). */
export function searchMaps(project: number, view: number, maps: string[]) {
  const forms = formsOf(project, view)
  const form = forms.searches.Global
  const known = form.map.split('|').map((map) => map.trim())
  form.map = [...known, ...maps.filter((map) => !known.includes(map))].filter(Boolean).join('|')
  forms.mode = 'Global'
  openTool('map/search')
}
