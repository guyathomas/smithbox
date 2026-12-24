import { callApp, platform, resource, useProject, type Event, type ProjectApi } from '$lib/api'
import type { Outdated } from '$lib/kit'
import { report, useView } from '$lib/shell'
import type { GparamPanel, Searched } from '../../../bindings/ed-gparam/ui'
import type { Settings } from '../../../bindings/sb-settings/settings'

const isOf = (event: Event, project: number, view: number) =>
  event.kind === 'view-changed' &&
  event.project === project &&
  event.editor === 'gparam' &&
  event.view === view &&
  event.change !== 'Closed'

/** What the panels show beside their lists. */
export const panelOutdated =
  (project: number, view: () => number) =>
  (event: Event, value: { docs: number[] } | null | undefined): boolean =>
    isOf(event, project, view()) ||
    event.kind === 'settings-changed' ||
    event.kind === 'locale-changed' ||
    (event.kind === 'doc-changed' &&
      event.project === project &&
      (!value || event.docs.some((doc) => value.docs.includes(doc))))

/** The view keeps what is shown and searched, so a list has no other arguments and is made anew when that changes. */
export const listOutdated =
  (project: number, view: () => number) =>
  (event: Event, docs: number[]): Outdated | undefined => {
    if (isOf(event, project, view())) {
      return event.kind === 'view-changed' && event.change === 'Selection' ? 'rows' : 'list'
    }
    if (event.kind === 'settings-changed' || event.kind === 'locale-changed') return 'list'
    // The mark of an unsaved file
    if (event.kind === 'files-changed' && event.project === project) return 'rows'
    if (event.kind !== 'doc-changed' || event.project !== project) return undefined
    if (!event.docs.some((doc) => docs.includes(doc))) return undefined
    return event.cause.kind === 'Live' ? 'rows' : 'list'
  }

/** The files on their way, so that not every panel of a view reads them. */
const opening = new Set<string>()

/** Reads the file that a view shows. A failure comes back in the `error` of the panel. */
export async function openShown(api: ProjectApi, view: number, panel: GparamPanel) {
  if (!panel.file || panel.doc !== null || panel.error !== null) return
  const key = `${api.id}/${view}/${panel.file.path}`
  if (opening.has(key)) return
  opening.add(key)
  try {
    await api.startTask('gparam/view/open-file', { view }).done
  } catch {
    // The panels show it
  } finally {
    opening.delete(key)
  }
}

/** What each of the four panels needs. Call it while the component is made. */
export function useGparam() {
  const api = useProject()
  const view = useView()
  const answer = resource(() => api.call('gparam/view', { view: view.view }), {
    outdated: panelOutdated(api.id, () => view.view),
  })
  $effect(() => {
    if (answer.value) void openShown(api, view.view, answer.value)
  })
  return {
    api,
    view,
    answer,
    get panel(): GparamPanel | undefined {
      return answer.value
    },
    outdated: listOutdated(api.id, () => view.view),
    search: (list: Searched, text: string, exact: boolean) =>
      api.call('gparam/view/search', { view: view.view, list, search: { text, exact } }),
  }
}

/** Settings that follow what is set elsewhere. */
export function settingsOf<const K extends keyof Settings>(keys: readonly K[]) {
  const stored = resource<Partial<Settings>>(() => callApp('settings/get', { keys: [...keys] }), {
    outdated: (event) =>
      event.kind === 'settings-changed' && (!event.keys.length || keys.some((key) => event.keys.includes(key))),
  })
  return {
    get values(): Partial<Pick<Settings, K>> {
      return stored.value ?? {}
    },
    set: (values: Partial<Pick<Settings, K>>) => void callApp('settings/set', { values }).catch(report),
  }
}

export const run = (done: Promise<unknown>) => void done.catch(report)
export const copyText = (text: string) => run(platform.writeClipboard(text))
