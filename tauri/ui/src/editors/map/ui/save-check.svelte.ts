import { SvelteMap } from 'svelte/reactivity'
import { ApiError, callApp, type ProjectApi, type ProjectId } from '$lib/api'
import { t } from '$lib/kit'
import { report, saveAll, saveWith, type Place } from '$lib/shell'
import type { Checked, Problem, Severity } from '../../../bindings/ed-map/check-search'

export interface Found {
  checked: Checked
  /** What the objects of the problems were called then. */
  names: ReadonlyMap<number, string>
  /** Which maps were checked. */
  maps: string[]
  /** The save that was stopped: of everything, or of the maps. Without one the user only wanted to know. */
  save?: 'all' | 'maps' | undefined
}

/** The window stays where the user moves it, for every project. */
export const saveCheck = $state<{ showWarnings: boolean; place?: Place }>({ showWarnings: true })
/** What the open window of each project shows. */
export const found = new SvelteMap<ProjectId, Found>()
/** The projects that are being saved whatever is found. */
const passes = new Set<ProjectId>()

export const countOf = (problems: Problem[], severity: Severity) =>
  problems.filter((problem) => problem.severity === severity).length

async function look(api: ProjectApi, maps: string[], save?: Found['save']): Promise<Found> {
  const checked = await api.call('map/check', { maps })
  const objects = [...new Set(checked.problems.map(({ object }) => object))]
  const infos = objects.length ? await api.call('map/entities/info', { objects }) : []
  return { checked, maps, save, names: new Map(infos.map(({ id, shownName }) => [id, shownName])) }
}

/** The names of all open maps. */
const openMaps = async (api: ProjectApi) =>
  (await api.call('map/maps', { view: 0 })).filter(({ open }) => open).map(({ name }) => name)

/** False: the save has to wait, and the window says why (`PassesSaveCheck`). Without a view it is about all editors. */
export async function checkBeforeSave(api: ProjectApi, view: number | null, isClosing: boolean): Promise<boolean> {
  if (isClosing || passes.has(api.id)) return true
  const { MapEditor_SaveCheck_Enabled: isOn } = await callApp('settings/get', { keys: ['MapEditor_SaveCheck_Enabled'] })
  if (!isOn) return true
  const maps = await api.call('map/to-save')
  if (!maps.length) return true
  const now = await look(api, maps, view === null ? 'all' : 'maps')
  if (!now.checked.stopsSave) {
    // What the window shows is out of date
    found.delete(api.id)
    return true
  }
  found.set(api.id, now)
  const { problems } = now.checked
  const message = t('MAP_SaveCheck_Log_Stopped', countOf(problems, 'Error'), countOf(problems, 'Warning'))
  report(new ApiError({ code: 'Refused', message, details: null }))
  return false
}

/** Checks every open map. */
export async function checkNow(api: ProjectApi) {
  found.set(api.id, await look(api, await openMaps(api)))
}

export async function checkAgain(api: ProjectApi, { maps, save }: Found) {
  found.set(api.id, await look(api, maps, save))
}

/** Goes on with the save that was stopped. */
export async function saveAnyway(api: ProjectApi, { save }: Found) {
  found.delete(api.id)
  if (!save) return
  if (save === 'maps') {
    // Lights and the like aren't checked, and are saved too
    const maps = await openMaps(api)
    return saveWith(api.id, () => api.startTask('map/save', { maps }).done)
  }
  passes.add(api.id)
  try {
    // The other editors still ask what they have to
    await saveAll()
  } finally {
    passes.delete(api.id)
  }
}
