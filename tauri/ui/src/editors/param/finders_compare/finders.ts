/** What the six finders ask for and what their results show (`Tools/Finders/*.cs`). */
import { t } from '$lib/kit'
import type { Finder, Search } from '../../../bindings/ed-param/finders_compare'
import { wholeNumber } from '../ui_shell_lists/shared'

export interface Column {
  /** The key of its name. */
  title: string
  /** Where it is in the cells of the list `param/find`. */
  cell: number
  /** Of a grid. */
  width: string
}

const param: Column = { title: 'PARAM_Find_Col_Param', cell: 0, width: 'minmax(0, 1.2fr)' }
const id: Column = { title: 'PARAM_RowWindow_Col_ID', cell: 1, width: 'minmax(2.5rem, 0.7fr)' }
const name: Column = { title: 'PARAM_RowWindow_Col_Name', cell: 2, width: 'minmax(0, 1fr)' }
const field = (cell: number): Column => ({ title: 'PROPS_Field', cell, width: 'minmax(0, 1.2fr)' })
const value: Column = { title: 'PROPS_Value', cell: 5, width: 'minmax(2.5rem, 0.7fr)' }

interface FinderInfo {
  /** Keys of texts. */
  tab: string
  hint: string
  input: string
  inputHint: string
  inputTip?: string
  columns: Column[]
  /** Which cell is the internal name of the field. The one after it is its community name. */
  field?: number
}

/** In the order of their tabs. */
export const finders = {
  FieldNames: {
    tab: 'PARAM_DataFinder_Tab_Field_Names',
    hint: 'PARAM_FieldNameFinder_Hint',
    input: 'PARAM_FieldNameFinder_Name',
    inputHint: 'PARAM_DataFinder_Search_Hint',
    columns: [param, field(1)],
    field: 1,
  },
  FieldValues: {
    tab: 'PARAM_DataFinder_Tab_Field_Values',
    hint: 'PARAM_FieldValueFinder_Hint',
    input: 'PARAM_FieldValueFinder_Value',
    inputHint: 'PARAM_DataFinder_Search_Value_Hint',
    columns: [param, id, name, field(3), value],
    field: 3,
  },
  RowNames: {
    tab: 'PARAM_DataFinder_Tab_Row_Names',
    hint: 'PARAM_RowNameFinder_Hint',
    input: 'PARAM_RowNameFinder_Row_Name',
    inputHint: 'PARAM_DataFinder_Search_Hint',
    columns: [param, id, name],
  },
  RowIds: {
    tab: 'PARAM_DataFinder_Tab_Row_IDs',
    hint: 'PARAM_RowIdFinder_Hint',
    input: 'PARAM_RowIdFinder_Input_Row_ID',
    inputHint: '',
    inputTip: 'PARAM_RowIdFinder_Input_Row_ID_TT',
    columns: [param, id, name],
  },
  ValueSets: {
    tab: 'PARAM_DataFinder_Tab_Field_Value_Sets',
    hint: 'PARAM_ValueSetFinder_Hint',
    input: 'PARAM_ValueSetFinder_Value_Set',
    inputHint: 'PARAM_DataFinder_Search_Value_Set_Hint',
    inputTip: 'PARAM_ValueSetFinder_Search_TT',
    columns: [param, field(1)],
    field: 1,
  },
  IdSets: {
    tab: 'PARAM_DataFinder_Tab_Row_ID_Sets',
    hint: 'PARAM_IdSetFinder_Hint',
    input: 'PARAM_IdSetFinder_ID_Set',
    inputHint: 'PARAM_DataFinder_Search_ID_Set_Hint',
    inputTip: 'PARAM_IdSetFinder_Search_TT',
    columns: [param],
  },
} as const satisfies Record<Finder, FinderInfo>

export const infoOf = (finder: Finder): FinderInfo => finders[finder]

/** What is typed and chosen in one finder. */
export interface Form {
  text: string
  start: string
  end: string
  id: string
  index: string
  exact: boolean
  communityNames: boolean
  descriptions: boolean
  range: boolean
  firstOnly: boolean
  /** The results show community names. */
  showCommunityNames: boolean
  targets: string[]
}

export const newForm = (): Form => ({
  text: '',
  start: '',
  end: '',
  id: '-1',
  index: '-1',
  exact: false,
  communityNames: true,
  descriptions: true,
  range: false,
  firstOnly: false,
  showCommunityNames: false,
  targets: [],
})

/** A row ID, or nothing when no row can have it. */
export function rowId(text: string): number | undefined {
  const number = wholeNumber(text)
  return number !== undefined && number >= -0x80000000 && number <= 0x7fffffff ? number : undefined
}

/** The place of a row in its param; null is any. Undefined when it is neither. */
export function rowIndex(text: string): number | null | undefined {
  const number = rowId(text)
  if (number === undefined || number < -1) return undefined
  return number === -1 ? null : number
}

/** Undefined while an ID or an index isn't one. */
export function searchOf(finder: Finder, form: Form): Search | undefined {
  const { text, start, end, exact, communityNames, descriptions, range, firstOnly } = form
  const [id, index] = [rowId(form.id), rowIndex(form.index)]
  switch (finder) {
    case 'FieldNames':
      return { kind: finder, text, exact, communityNames, descriptions }
    case 'FieldValues':
      return { kind: finder, text, range, start, end, firstOnly }
    case 'RowNames':
      return index === undefined ? undefined : { kind: finder, text, index }
    case 'RowIds':
      return id === undefined || index === undefined ? undefined : { kind: finder, id, index }
    default:
      return { kind: finder, text }
  }
}

/** What was searched for, as it is shown above the results. */
export function termOf(search: Search): string {
  const text =
    search.kind === 'RowIds'
      ? String(search.id)
      : search.kind === 'FieldValues' && search.range
        ? `${search.start} -> ${search.end}`
        : search.text
  if (!('index' in search) || search.index === null) return text
  return `${text} (${t('PARAM_RowIdFinder_Input_Row_Index')}: ${search.index})`
}

/** The search of the fields panel for one field: its name is a pattern there, in which a space ends it. */
export const onlyField = (name: string) => `^${name.replace(/[^\w ]/g, '\\$&').replaceAll(' ', '\\s')}$`
