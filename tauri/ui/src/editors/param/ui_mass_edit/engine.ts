/** What the page takes from the script engine. The bindings of `param-mass-edit-engine` replace it once they are there. */
import type { ProjectApi } from '$lib/api'

export interface MassEditResult {
  outcome: 'Success' | 'ParseError' | 'OperationError'
  text: string
  changed: number
  params: { param: string; rows: number; fields: number; added: number }[]
}

/** A filter, an operation, or a function that gives an argument its value. The texts are in the user's language. */
export interface Help<K extends string = string> {
  kind: K
  /** Empty for the filter that is used when a search begins with no other name. */
  name: string
  /** What each argument is. */
  args: string[]
  text: string
  /** Only of use with params of other projects to compare with. */
  forOthers: boolean
}

export type FilterKind = 'GivenRows' | 'Vars' | 'Params' | 'Rows' | 'Fields'
export type OperationKind = 'Global' | 'Row' | 'Field' | 'Variable' | 'Argument'

export interface Variable {
  name: string
  value: string
}

export interface MassEditHelp {
  filters: Help<FilterKind>[]
  operations: Help<OperationKind>[]
  /** Whether params of other projects are loaded. */
  others: boolean
  variables: Variable[]
}

declare module '$lib/api' {
  interface ProjectCommands {
    'param/mass-edit/apply': { args: { view: number; script: string }; result: MassEditResult }
    'param/mass-edit/preview': { args: { view: number; script: string }; result: MassEditResult }
    'param/mass-edit/help': { args: null; result: MassEditHelp }
  }
}

/** What can be written now, so without what needs params of others or copied rows when there are none. */
export async function helpOf(api: ProjectApi): Promise<MassEditHelp> {
  const [help, copied] = await Promise.all([api.call('param/mass-edit/help'), api.call('param/clipboard')])
  const isOfUse = ({ forOthers }: Help) => help.others || !forOthers
  return {
    ...help,
    filters: help.filters.filter(
      (filter) => isOfUse(filter) && (copied || filter.kind !== 'GivenRows' || filter.name !== 'clipboard'),
    ),
    operations: help.operations.filter(isOfUse),
  }
}
