import type { FilterKind, Help, MassEditHelp, OperationKind } from './engine'

const helpFor = <K extends string>(kind: K, name: string, ...args: string[]): Help<K> => ({
  kind,
  name,
  args,
  text: `About ${name}`,
  forOthers: name.startsWith('aux'),
})
const filter = helpFor<FilterKind>
const operation = helpFor<OperationKind>

/** A few of each kind, for tests. */
export const help: MassEditHelp = {
  filters: [
    filter('GivenRows', 'selection'),
    filter('GivenRows', 'clipboard'),
    filter('Vars', 'vars', 'variable names'),
    filter('Params', 'param', 'param name'),
    filter('Params', 'modified'),
    filter('Params', 'auxmodified', 'project'),
    filter('Rows', 'id', 'row id'),
    filter('Rows', 'name', 'row name'),
    filter('Rows', 'modified'),
    filter('Rows', '', 'row name or id'),
    filter('Fields', 'prop', 'field', 'value'),
    filter('Fields', '', 'field name'),
  ],
  operations: [
    operation('Global', 'clear'),
    operation('Global', 'newvar', 'name', 'value'),
    operation('Row', 'copyN', 'count'),
    operation('Row', 'paste'),
    operation('Field', '=', 'new value'),
    operation('Field', '+', 'number'),
    operation('Field', 'replace', 'old text', 'new text'),
    operation('Argument', 'field', 'field name'),
    operation('Argument', 'self'),
    operation('Argument', 'auxfield', 'project', 'field'),
  ],
  others: false,
  variables: [{ name: 'speed', value: '3' }],
}
