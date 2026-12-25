import { tick } from 'svelte'
import { callApp, onEvent } from '$lib/api'
import { activeContext, defineMenus, defineShortcuts, defineTools, report, type Context } from '$lib/shell'
import {
  exportNames,
  generateNames,
  importFile,
  importNames,
  openExport,
  openImport,
  saveAll,
  saveExport,
  type Target,
} from './actions'
import { followLink } from './links'
import { live } from './live.svelte'
import { toolsMenu, type TransferActions } from './menus'
import { NAME } from './state.svelte'

const actionsOf = (at: Target): TransferActions => ({
  show: (rows, field) => openExport(at, rows, field),
  save: (rows, field) => saveExport(at, rows, field),
  saveAll: (modified) => saveAll(at, modified),
  import: (field) => openImport(at, field),
  importFile: (field) => importFile(at, field),
  set: (values) => void callApp('settings/set', { values }).catch(report),
  importNames: (from, all) => importNames(at, from, all),
  exportNames: (format, all) => exportNames(at, format, all),
  generateNames: (scope) => generateNames(at, scope),
})

defineMenus({
  editor: 'param',
  more: [
    {
      label: 'PARAM_Tools_Header_Tools',
      items: ({ api, view }) => (api ? toolsMenu(live(), actionsOf({ api, view })) : []),
    },
  ],
})

const run = (act: (actions: TransferActions) => void) => (context: Context) => {
  const { api, view } = context
  if (!api) return false
  act(actionsOf({ api, view }))
  return true
}
const context = 'param'
defineShortcuts([
  { id: 'ParamEditor_Import_CSV', context, run: run((act) => act.import()) },
  { id: 'ParamEditor_Export_CSV', context, run: run((act) => act.show('All')) },
  { id: 'ParamEditor_Export_CSV_Names', context, run: run((act) => act.show('Selected', NAME)) },
  { id: 'ParamEditor_Export_CSV_Param', context, run: run((act) => act.show('All')) },
  { id: 'ParamEditor_Export_CSV_All_Rows', context, run: run((act) => act.show('All')) },
  { id: 'ParamEditor_Export_CSV_Modified_Rows', context, run: run((act) => act.show('Modified')) },
  { id: 'ParamEditor_Export_CSV_Selected_Rows', context, run: run((act) => act.show('Selected')) },
])

onEvent('navigate', async ({ project, command }) => {
  if (!command.startsWith('param/menu/massEdit')) return
  // The shell goes to the editor first
  await tick()
  const context = activeContext()
  if (context?.editor === 'param' && context.api?.id === project) {
    followLink(command, actionsOf({ api: context.api, view: context.view }))
  }
})

export default defineTools({
  'param/row-names': {
    title: 'PARAM_RowNames_Header',
    category: 'EDITOR_ToolCategory_Rows',
    load: () => import('./RowNames.svelte'),
  },
  'param/data-transfer': {
    title: 'PARAM_DataTransfer_Header_Data_Transfer',
    category: 'EDITOR_ToolCategory_Data',
    load: () => import('./DataTransfer.svelte'),
  },
})
