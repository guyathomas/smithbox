import type { ProjectApi } from '$lib/api'
import type { MassEditForm } from './state.svelte'

/** Finds what the inputs of Mass Edit say. */
export function startFind(api: ProjectApi, view: number, form: MassEditForm) {
  const { inputs } = form
  form.found = JSON.stringify(inputs)
  form.finds++
  return form.job.run((options) => api.startTask('tae/mass-edit/find', { view, ...inputs }, options))
}
