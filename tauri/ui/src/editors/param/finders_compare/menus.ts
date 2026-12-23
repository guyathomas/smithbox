/** The part of the Tools menu that is about comparing (`ParamComparisonTool.DisplayDropdown`). */
import type { ProjectApi } from '$lib/api'
import { t, type MenuItem } from '$lib/kit'
import { openTool, report } from '$lib/shell'
import { keptOf, loadOther, othersOf } from './state.svelte'

export const clearRow = (api: ProjectApi, view: number) => api.call('param/rows/compare', { view, row: null })

export async function clearField(api: ProjectApi, view: number) {
  const { compareField, paramName } = await api.call('param/rows/panel', { view })
  if (compareField !== null) await api.call('param/fields/compare', { view, param: paramName, path: null })
}

/** The tool with the report. The C# has a window for it, with the same content. */
function viewReport(api: ProjectApi) {
  keptOf(api).comparison = 'Report'
  openTool('param/comparison')
}

async function load(api: ProjectApi, guid: string) {
  const failure = await loadOther(api, guid)
  // The page that shows it may not be there
  if (failure) report(failure)
}

export function comparisonMenu(api: ProjectApi, view: number): MenuItem {
  const projects = othersOf(api).value
  const loaded = projects?.loaded ?? []
  const unload = (name: string | null) => () => void api.call('param/compare/unload', { name }).catch(report)
  return {
    label: t('PARAM_Tools_Header_Data_Comparison'),
    items: [
      {
        label: t('PARAM_Comparison_Menu_Header_Report'),
        items: [
          {
            label: t('PARAM_Comparison_Menu_View_Report'),
            tip: t('PARAM_Comparison_Menu_View_Report_TT'),
            onselect: () => viewReport(api),
          },
        ],
      },
      {
        label: t('PARAM_Comparison_Menu_Header_Param_Compare'),
        items: [
          {
            label: t('PARAM_Comparison_Menu_Header_Select_Project'),
            disabled: !projects?.available.length,
            items: projects?.available.map(({ guid, name }) => ({
              label: name,
              onselect: () => void load(api, guid),
            })),
          },
          {
            label: t('PARAM_Comparison_Menu_Header_Clear_Param_Compare'),
            disabled: !loaded.length,
            items: loaded.map(({ name }) => ({ label: name, onselect: unload(name) })),
          },
          {
            label: t('PARAM_Comparison_Menu_Clear_All'),
            tip: t('PARAM_Comparison_Menu_Clear_All_TT'),
            disabled: !loaded.length,
            onselect: unload(null),
          },
        ],
      },
      {
        label: t('PARAM_Comparison_Menu_Header_Row_Compare'),
        items: [
          {
            label: t('PARAM_Comparison_Menu_Clear_Row_Compare'),
            tip: t('PARAM_Comparison_Menu_Clear_Row_Compare_TT'),
            onselect: () => void clearRow(api, view).catch(report),
          },
        ],
      },
      {
        label: t('PARAM_Comparison_Menu_Header_Field_Compare'),
        items: [
          {
            label: t('PARAM_Comparison_Menu_Clear_Field_Compare'),
            tip: t('PARAM_Comparison_Menu_Clear_Field_Compare_TT'),
            onselect: () => void clearField(api, view).catch(report),
          },
        ],
      },
    ],
  }
}
