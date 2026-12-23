import { resource, type ProjectApi } from '$lib/api'
import type { Script } from '../../../bindings/ed-param/ui_mass_edit'

/** The scripts of the program and of the project. Call it while a component is made. */
export const templatesOf = (api: ProjectApi) =>
  resource(() => api.startTask('param/scripts/list').done, { outdated: () => false })

/** The first one until the user chooses. After the list was read again, the one with the same name. */
export const chosenOf = (scripts: readonly Script[] = [], template: Script | undefined): Script | undefined =>
  scripts.find((script) => script === template) ??
  scripts.find((script) => script.name === template?.name) ??
  scripts[0]
