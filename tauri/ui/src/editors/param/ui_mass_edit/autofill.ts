/**
 * What the autofill menu offers and what it writes (`AutoFill.cs`, `AutoFillSearchEngine.cs`). A command is written in steps:
 * each has one or more sections of filters or operations, and what is chosen from one says what the next step has.
 */
import type {
  MassEditFilterKind,
  MassEditHelp,
  MassEditOperationKind,
} from '../../../bindings/ed-param/mass_edit_engine'
import type { Help } from './engine'

/** What is being written: a whole command, its end after the fields, or the search of one of the lists. */
export type Part = 'Command' | 'Operation' | 'Params' | 'Rows' | 'Fields'

export interface Section {
  /** The key of its heading. */
  title: string
  entries: Help[]
  isOperation: boolean
  /** `!` can be put before its filters. */
  canInvert: boolean
  /** What another condition is chosen from. Undefined: there can be only one. */
  others: (() => Section[]) | undefined
  /** What follows it. Undefined: nothing does. */
  next: (() => Section[]) | undefined
}

export interface Choice {
  args: readonly string[]
  invert: boolean
  /** Another condition follows. */
  more: boolean
}

export function sections(help: MassEditHelp, part: Part): Section[] {
  const filters = (kind: MassEditFilterKind) => help.filters.filter((filter) => filter.kind === kind)
  const operation = (kind: MassEditOperationKind, title: string): Section => ({
    title,
    entries: help.operations.filter((operation) => operation.kind === kind),
    isOperation: true,
    canInvert: false,
    others: undefined,
    next: undefined,
  })
  const filter = (kind: MassEditFilterKind, title: string, next: Section['next'], withDefault = false): Section => {
    const section: Section = {
      title,
      entries: filters(kind).filter(({ name }) => name || withDefault),
      isOperation: false,
      canInvert: true,
      others: () => [section],
      next,
    }
    return section
  }
  const plain = (section: Section, others?: Section['others']): Section => ({ ...section, canInvert: false, others })

  const ofParams = (next: Section['next']) => filter('Params', 'PARAM_MassEdit_AutoFill_Select_Params', next)
  const ofRows = (next: Section['next']) => filter('Rows', 'PARAM_MassEdit_AutoFill_Select_Rows', next)
  const ofFields = (next: Section['next'], withDefault: boolean) =>
    filter('Fields', 'PARAM_MassEdit_AutoFill_Select_Fields', next, withDefault)
  if (part === 'Params') return [ofParams(undefined)]
  if (part === 'Rows') return [ofRows(undefined)]
  if (part === 'Fields') return [ofFields(undefined, false)]

  const inFields = () => [operation('Field', 'PARAM_MassEdit_AutoFill_Select_Field_Op')]
  if (part === 'Operation') return inFields()

  const inRows = () => [ofFields(inFields, true), operation('Row', 'PARAM_MassEdit_AutoFill_Select_Row_Op')]
  const given = filter('GivenRows', 'PARAM_MassEdit_AutoFill_Select_Param_And_Rows', inRows)
  const variables = filter('Vars', 'PARAM_MassEdit_AutoFill_Select_Variables', () => [
    operation('Variable', 'PARAM_MassEdit_AutoFill_Select_Value_Op'),
  ])
  return [
    // Which rows were given comes first. Every further condition is about the rows
    plain(given, () => [plain(ofRows(inRows))]),
    ofParams(() => [ofRows(inRows)]),
    operation('Global', 'PARAM_MassEdit_AutoFill_Select_Global_Op'),
    ...(help.variables.length ? [plain(variables)] : []),
  ]
}

/** Whether everything it needs is filled in. */
export const isFilled = (entry: Help, args: readonly string[]) => entry.args.every((_, index) => !!args[index])

/** For an argument in a command, which a `;` or `:` of its own would end. */
const escaped = (text: string) => text.replace(/(?<!\\)[;:]/g, '\\$&')

/**
 * Quotes for what would be read as something else: a `$` without the name of a variable, such as that of the group `$1`, and
 * a `\` at the end, which would take away what ends the argument.
 */
function quoted(help: MassEditHelp, text: string): string {
  const isVariable = /^\$[a-z_]/i.test(text) || help.variables.some(({ name }) => text === `$${name}`)
  return (text.startsWith('$') && !isVariable) || text.endsWith('\\') ? `"${text}"` : text
}

/** The text of one step. The next one's is put right behind it. */
export function write(help: MassEditHelp, section: Section, entry: Help, { args, invert, more }: Choice): string {
  if (section.isOperation) {
    const written = args.map((arg) => escaped(quoted(help, arg)))
    return `${[entry.name, written.join(':')].filter(Boolean).join(' ')};`
  }
  // In the search of a list, where nothing follows, they separate nothing
  const words = [entry.name, ...(section.next ? args.map(escaped) : args)].filter(Boolean).join(' ')
  // A search has no quotes for a `\` at its end, but a space there doesn't count
  const colon = words.endsWith('\\') ? ' : ' : ': '
  return `${invert ? '!' : ''}${words}${more ? ' && ' : section.next ? colon : ''}`
}

/** The step after it. Empty at the end of what is written. */
export const follow = (section: Section, more: boolean): Section[] => (more ? section.others : section.next)?.() ?? []

/** What a function writes into an argument. */
export const writeArgument = (entry: Help, args: readonly string[]) => [entry.name, ...args].join(' ')
