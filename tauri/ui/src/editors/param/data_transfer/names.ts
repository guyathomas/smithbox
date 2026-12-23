/** The edits of row names, for the page and the dialogs. */
import type { ProjectApi } from '$lib/api'
import { t } from '$lib/kit'
import type { NameAdjustment, TransferReport } from '../../../bindings/ed-param/data_transfer'
import { wholeNumber } from '../ui_shell_lists/shared'
import type { NameEdit } from './actions'
import { refusal, type NamesDraft } from './state.svelte'

/** Those that are selected in the view when `rows` is null. */
export interface EditedRows {
  view: number
  rows: number[] | null
}

/** Why it can't be done with what was entered. */
function problemOf(edit: NameEdit, draft: NamesDraft): string | undefined {
  if (edit === 'Alias') return undefined
  if (edit === 'Replace') return draft.texts.some(Boolean) ? undefined : t('PARAM_RowNames_Enter_Text')
  if (!draft.text) return t('PARAM_RowNames_Enter_Text')
  return edit === 'Insert' && indexOf(draft) === undefined ? t('PARAM_RowNames_Invalid_Index') : undefined
}

function indexOf({ at }: NamesDraft): number | undefined {
  const index = wholeNumber(at)
  return index !== undefined && index >= 0 && index <= 0x7fffffff ? index : undefined
}

function adjustment(edit: Exclude<NameEdit, 'Replace' | 'Alias'> | 'Clear', draft: NamesDraft): NameAdjustment {
  if (edit === 'Clear') return { kind: edit }
  return edit === 'Insert'
    ? { kind: edit, text: draft.text, at: indexOf(draft) ?? 0 }
    : { kind: edit, text: draft.text }
}

/** Gives what there is to say about it. `field` is the one for the aliases. */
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
  const changes =
    edit === 'Replace'
      ? await api.call('param/names/replace', { ...of, texts: [...draft.texts], by: draft.by })
      : await api.call('param/names/adjust', { ...of, adjust: adjustment(edit, draft) })
  return changes ? undefined : { message: t('PARAM_RowNames_Unchanged'), notes: [], files: [], changed: 0, added: 0 }
}
