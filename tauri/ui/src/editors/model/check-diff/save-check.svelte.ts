import { SvelteMap } from 'svelte/reactivity'
import { ApiError, callApp, type ProjectApi, type ProjectId } from '$lib/api'
import { t } from '$lib/kit'
import { report, saveAll, saveWith, type Place } from '$lib/shell'
import type { CheckedModels, ModelProblem, ModelProblemSeverity } from '../../../bindings/ed-model/check_diff'

export interface Found {
  checked: CheckedModels
  /** The save that was stopped: of everything, or of one model. Without one the user only wanted to know. */
  save?: 'all' | { model: number } | undefined
}

/** The window stays where the user moves it, for every project. */
export const saveCheck = $state<{ showWarnings: boolean; showNotes: boolean; place?: Place }>({
  showWarnings: true,
  showNotes: false,
})
/** What the open window of each project shows. */
export const found = new SvelteMap<ProjectId, Found>()
/** The projects that are being saved whatever is found. */
const passes = new Set<ProjectId>()

export const countOf = (problems: ModelProblem[], severity: ModelProblemSeverity) =>
  problems.filter((problem) => problem.severity === severity).length

/** False: the save has to wait, and the window says why. Without a view it is about all models (`PassesSaveCheck`). */
export async function checkBeforeSave(api: ProjectApi, view: number | null, isClosing: boolean): Promise<boolean> {
  if (isClosing || passes.has(api.id)) return true
  const { ModelEditor_SaveCheck_Enabled: isOn } = await callApp('settings/get', {
    keys: ['ModelEditor_SaveCheck_Enabled'],
  })
  if (!isOn) return true
  const checked = await api.call('model/check', { view, models: null })
  const [model] = checked.models
  if (model === undefined) return true
  if (!checked.stopsSave) {
    // What the window shows is out of date
    found.delete(api.id)
    return true
  }
  found.set(api.id, { checked, save: view === null ? 'all' : { model } })
  const { problems } = checked
  const message = t('MODEL_SaveCheck_Log_Stopped', countOf(problems, 'Error'), countOf(problems, 'Warning'))
  report(new ApiError({ code: 'Refused', message, details: null }))
  return false
}

export async function checkNow(api: ProjectApi, model: number) {
  found.set(api.id, { checked: await api.call('model/check', { view: null, models: [model] }) })
}

export async function checkAgain(api: ProjectApi, { checked, save }: Found) {
  found.set(api.id, { checked: await api.call('model/check', { view: null, models: checked.models }), save })
}

/** Goes on with the save that was stopped. */
export async function saveAnyway(api: ProjectApi, { save }: Found) {
  found.delete(api.id)
  if (!save) return
  if (save !== 'all') return saveWith(api.id, () => api.startTask('model/save', save).done)
  passes.add(api.id)
  try {
    // The other editors still ask what they have to
    await saveAll()
  } finally {
    passes.delete(api.id)
  }
}
