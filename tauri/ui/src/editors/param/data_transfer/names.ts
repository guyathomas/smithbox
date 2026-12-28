/** The edits of row names, for the page and the dialogs. */
import type { ProjectApi } from '$lib/api'
import { t } from '$lib/kit'
import type { FieldChoice, NameAdjustment, NamesPanel, TransferReport } from '../../../bindings/ed-param/data_transfer'
import { wholeNumber } from '../ui_shell_lists/shared'
import type { NameEdit, ReferenceEdit } from './actions'
import { refusal, type NamesDraft } from './state.svelte'

/** Those that are selected in the view when `rows` is null. */
export interface EditedRows {
  view: number
  rows: number[] | null
}

export function isReference(edit: NameEdit | 'Clear'): edit is ReferenceEdit {
  return edit === 'Rows' || edit === 'Texts' || edit === 'RowTexts' || edit === 'Give'
}

export function nameFields(panel: NamesPanel | undefined, edit?: NameEdit): FieldChoice[] {
  if (!panel) return []
  if (edit === 'Alias') return panel.aliasFields
  if (edit === 'Give' || edit === 'Rows') return panel.rowFields
  if (edit === 'Texts') return panel.textFields
  if (edit !== undefined) return []
  const fields = [...panel.aliasFields, ...panel.rowFields, ...panel.textFields]
  return [...new Map(fields.map((field) => [field.path, field])).values()]
}

/** The menu and dialog can choose from all relevant fields. The tool page has one shared target. */
export function nameUnavailable(edit: NameEdit | 'Clear', panel?: NamesPanel, field?: string): false | string {
  if (edit === 'RowTexts') return panel?.rowTexts ? false : t('PARAM_RowNames_No_Row_Text')
  if (edit !== 'Alias' && !isReference(edit)) return false
  const choices = nameFields(panel, edit)
  if (choices.length === 0) {
    if (edit === 'Alias') return t('PARAM_RowNames_No_Alias_Fields')
    return t(edit === 'Texts' ? 'PARAM_RowNames_No_Text_Fields' : 'PARAM_RowNames_No_Row_Fields')
  }
  return field === undefined || choices.some(({ path }) => path === field) ? false : t('PARAM_RowNames_Other_Field')
}

/** Why it can't be done with what was entered. */
function problemOf(edit: NameEdit, draft: NamesDraft): string | undefined {
  if (edit === 'Alias' || isReference(edit)) return undefined
  if (edit === 'Replace') return draft.texts.some(Boolean) ? undefined : t('PARAM_RowNames_Enter_Text')
  if (!draft.text) return t('PARAM_RowNames_Enter_Text')
  return edit === 'Insert' && indexOf(draft) === undefined ? t('PARAM_RowNames_Invalid_Index') : undefined
}

function indexOf({ at }: NamesDraft): number | undefined {
  const index = wholeNumber(at)
  return index !== undefined && index >= 0 && index <= 0x7fffffff ? index : undefined
}

function adjustment(
  edit: Exclude<NameEdit, 'Replace' | 'Alias' | ReferenceEdit> | 'Clear',
  draft: NamesDraft,
): NameAdjustment {
  if (edit === 'Clear') return { kind: edit }
  return edit === 'Insert'
    ? { kind: edit, text: draft.text, at: indexOf(draft) ?? 0 }
    : { kind: edit, text: draft.text }
}

/** The optional target is the internal path of a field, including its index for repeated names. */
export async function editNames(
  api: ProjectApi,
  of: EditedRows,
  edit: NameEdit | 'Clear',
  draft: NamesDraft,
  field: string,
): Promise<TransferReport | undefined> {
  const problem = edit === 'Clear' ? undefined : problemOf(edit, draft)
  if (problem) throw refusal(problem)
  if (edit === 'Alias') {
    return api.call('param/names/from-alias', { ...of, field, append: draft.append, prefix: draft.prefix })
  }
  if (isReference(edit)) {
    return api.call('param/names/from-reference', {
      ...of,
      field: edit === 'RowTexts' ? '' : field,
      from: edit === 'Give' ? null : edit,
      append: draft.append ? draft.prefix : null,
    })
  }
  const changes =
    edit === 'Replace'
      ? await api.call('param/names/replace', { ...of, texts: [...draft.texts], by: draft.by })
      : await api.call('param/names/adjust', { ...of, adjust: adjustment(edit, draft) })
  return changes ? undefined : { message: t('PARAM_RowNames_Unchanged'), notes: [], files: [], changed: 0, added: 0 }
}
