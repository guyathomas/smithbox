import type { ListRow, ProjectId } from '$lib/api'
import { t, type MenuItem } from '$lib/kit'
import { openTool } from '$lib/shell'
import type { GparamSearchMode } from '../../../bindings/ed-gparam/search_massedit'
import type { GparamPanel } from '../../../bindings/ed-gparam/ui'
import { formsOf, type SearchForm } from './state.svelte'

type TargetKind = 'File' | 'Group' | 'Field' | 'Value'

const fill: Record<TargetKind, (form: SearchForm, row: ListRow, panel: GparamPanel) => void> = {
  File: (form, { cells }) => void (form.file = cells[2] ?? ''),
  Group: (form, { cells }) => void (form.group = cells[1] ?? ''),
  Field: (form, { cells }) => void (form.field = cells[1] ?? ''),
  Value: (form, { cells }, { group, field }) => form.targetValue(group?.key ?? '', field?.key ?? '', cells[1] ?? ''),
}

/** For the menu of a list: puts a row into the inputs of a search, and shows them. */
export function targetMenu(
  kind: TargetKind,
  project: ProjectId,
  view: number,
  row: ListRow | undefined,
  panel: GparamPanel,
): MenuItem[] {
  if (!row) return []
  const texts = `GPARAM_${kind}List_Context_Target`
  const target = (mode: GparamSearchMode): MenuItem => ({
    label: t(`${texts}_In_${mode}_Search`),
    tip: t(`${texts}_In_${mode}_Search_TT`),
    onselect: () => {
      const forms = formsOf(project, view)
      fill[kind](forms.searches[mode], row, panel)
      forms.mode = mode
      openTool('gparam/search')
    },
  })
  // A search in the file of the view isn't about others
  const items = kind === 'File' ? [target('Global')] : [target('Local'), target('Global')]
  return ['-', { label: t(`${texts}_Header`), items }]
}
