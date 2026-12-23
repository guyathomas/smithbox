import type { ProjectApi } from '$lib/api'
import type { MassEditFilter, MassEditHelp, MassEditOperation } from '../../../bindings/ed-param/mass_edit_engine'

/** Also a function that gives an argument its value: they are listed as operations. */
export type Help = MassEditFilter | MassEditOperation

/** What can be written now, so without what needs params of others or copied rows when there are none. */
export async function helpOf(api: ProjectApi): Promise<MassEditHelp> {
  const help = await api.call('param/mass-edit/help')
  const isOfUse = ({ forOthers }: Help) => help.others.length > 0 || !forOthers
  const hasRows = ({ kind, name }: Help) => help.hasCopies || kind !== 'GivenRows' || name !== 'clipboard'
  return {
    ...help,
    filters: help.filters.filter((filter) => isOfUse(filter) && hasRows(filter)),
    operations: help.operations.filter(isOfUse),
  }
}
