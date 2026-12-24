import type { ProjectApi } from '$lib/api'
import type { MassEditForm } from './state.svelte'

/** Finds what the inputs of Mass Edit say. */
export const startFind = (api: ProjectApi, view: number, form: MassEditForm) => {
  const { query } = form
  return form.job.run((options) => api.startTask('gparam/mass-edit/find', { view, query }, options))
}
