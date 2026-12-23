/**
 * What the autofill menu offers and what it writes (`AutoFill.cs`, `AutoFillSearchEngine.cs`). A command is written in steps:
 * each has one or more sections of filters or operations, and what is chosen from one says what the next step has.
 */
import type { FilterKind, Help, MassEditHelp, OperationKind } from './engine'

/** What is being written: a whole command, or the search of one of the lists. */
export type Part = 'Command' | 'Params' | 'Rows' | 'Fields'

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
  const filters = (kind: FilterKind) => help.filters.filter((filter) => filter.kind === kind)
  const operation = (kind: OperationKind, title: string): Section => ({
    title,
    entries: help.operations.filter((operation) => operation.kind === kind),
    isOperation: true,
    canInvert: false,
    others: undefined,
    next: undefined,
  })
  const filter = (kind: FilterKind, title: string, next: Section['next'], withDefault = false): Section => {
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

  const inRows = () => [
    ofFields(() => [operation('Field', 'PARAM_MassEdit_AutoFill_Select_Field_Op')], true),
    operation('Row', 'PARAM_MassEdit_AutoFill_Select_Row_Op'),
  ]
  const given = filter('GivenRows', 'PARAM_MassEdit_AutoFill_Select_Param_And_Rows', inRows)
  const variables = filter('Vars', 'PARAM_MassEdit_AutoFill_Select_Variables', () => [
    operation('Field', 'PARAM_MassEdit_AutoFill_Select_Value_Op'),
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

/** The text of one step. The next one's is put right behind it. */
export function write(section: Section, entry: Help, { args, invert, more }: Choice): string {
  if (section.isOperation) return `${[entry.name, args.join(':')].filter(Boolean).join(' ')};`
  const name = entry.name && (invert ? `!${entry.name}` : entry.name)
  const end = more ? ' && ' : section.next ? ': ' : ''
  return [name, ...args].filter(Boolean).join(' ') + end
}

/** The step after it. Empty at the end of what is written. */
export const follow = (section: Section, more: boolean): Section[] => (more ? section.others : section.next)?.() ?? []

/** What a function writes into an argument. */
export const writeArgument = (entry: Help, args: readonly string[]) => [entry.name, ...args].join(' ')
