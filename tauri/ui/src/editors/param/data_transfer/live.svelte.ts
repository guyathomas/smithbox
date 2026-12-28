/** What the menus are about: the view that is active while one of them is open. */
import { createSubscriber } from 'svelte/reactivity'
import { callApp, onAnyEvent, type ProjectId } from '$lib/api'
import { activeContext, report } from '$lib/shell'
import type { CsvPanel, NamesPanel } from '../../../bindings/ed-param/data_transfer'
import type { Settings } from '../../../bindings/sb-settings/settings'
import { panelOutdated } from '../ui_shell_lists/shared'

const keys = [
  'Param_Export_Delimiter',
  'Param_CSV_Append_Only',
  'Param_CSV_Replace_Row',
  'Param_CSV_Ignore_Existing_Rows',
  'Param_RowNameImport_ReplaceEmptyNamesOnly',
] as const satisfies readonly (keyof Settings)[]
export type MenuSettings = Pick<Settings, (typeof keys)[number]>

export interface Live {
  csv: CsvPanel
  names: NamesPanel
  settings: MenuSettings
}

let now = $state.raw<{ project: ProjectId; view: number; value: Live }>()

function follow() {
  const context = activeContext()
  if (!context?.api) return
  const { api, view } = context
  const outdated = panelOutdated(api.id, () => view)
  let stopped = false
  let asking = false
  let again = false

  async function ask() {
    again = asking
    if (asking) return
    asking = true
    try {
      const [csv, names, settings] = await Promise.all([
        api.call('param/csv/panel', { view }),
        api.call('param/names/panel', { view, rows: null }),
        callApp('settings/get', { keys: [...keys] }) as Promise<MenuSettings>,
      ])
      if (!stopped) now = { project: api.id, view, value: { csv, names, settings } }
    } catch (error) {
      if (!stopped) report(error)
    }
    asking = false
    if (again && !stopped) void ask()
  }

  void ask()
  const stop = onAnyEvent((event) => {
    if (outdated(event, now?.value.csv)) void ask()
  })
  return () => {
    stopped = true
    stop()
  }
}

const subscribe = createSubscriber(follow)

/** Asked for and kept up to date while something on screen reads it. Undefined until the first answer. */
export function live(): Live | undefined {
  subscribe()
  const context = activeContext()
  return now && now.project === context?.api?.id && now.view === context.view ? now.value : undefined
}
