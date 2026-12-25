import { resource, useProject, type Event, type ProjectApi } from '$lib/api'
import type { Outdated } from '$lib/kit'
import { report, useView } from '$lib/shell'
import type { TimeActPanels } from '../../../bindings/ed-tae/ui'

const isOf = (event: Event, project: number, view: number) =>
  event.kind === 'view-changed' &&
  event.project === project &&
  event.editor === 'tae' &&
  event.view === view &&
  event.change !== 'Closed'

/** The search for sources goes on after the project is there, and says so with its progress. */
const isScan = (event: Event, project: number) =>
  event.kind === 'task' && event.project === project && event.command === 'tae/scan'

const isEdit = (event: Event, project: number, docs: number[]) =>
  event.kind === 'doc-changed' && event.project === project && event.docs.some((doc) => docs.includes(doc))

/** What the panels show beside their lists. */
export const panelOutdated =
  (project: number, view: () => number) =>
  (event: Event, value: { docs: number[] } | null | undefined): boolean =>
    isOf(event, project, view()) ||
    isScan(event, project) ||
    event.kind === 'locale-changed' ||
    (!value && event.kind === 'doc-changed' && event.project === project) ||
    isEdit(event, project, value?.docs ?? [])

/** Of the time acts and the animations. Their arguments say of what. */
export const listOutdated =
  (project: number, view: () => number) =>
  (event: Event, docs: number[]): Outdated | undefined => {
    if (isOf(event, project, view())) return 'rows'
    if (event.kind === 'locale-changed' || isEdit(event, project, docs)) return 'list'
    // The marks of what is unsaved
    return event.kind === 'files-changed' && event.project === project ? 'rows' : undefined
  }

export const sourcesOutdated =
  (project: number) =>
  (event: Event): Outdated | undefined => {
    if (event.kind === 'locale-changed' || isScan(event, project)) return 'list'
    // Another view can have opened one
    if (event.kind !== 'view-changed' && event.kind !== 'doc-changed' && event.kind !== 'files-changed')
      return undefined
    if (event.project !== project || (event.kind === 'view-changed' && event.editor !== 'tae')) return undefined
    return 'rows'
  }

/** The views that read, so that not every panel of one does it. */
const reading = new Set<string>()
/** What a view couldn't read. It isn't tried again until something else is selected. */
const failed = new Map<string, number | null>()

/** Reads the source that a view shows, and follows the links that waited for it. */
async function readShown(api: ProjectApi, view: number, { isWaiting, source }: TimeActPanels) {
  const key = `${api.id}/${view}`
  if (failed.get(key) !== source) failed.delete(key)
  if (!isWaiting || reading.has(key) || failed.has(key)) return
  reading.add(key)
  try {
    await api.startTask('tae/view/read', { view }).done
  } catch (error) {
    failed.set(key, source)
    report(error)
  } finally {
    reading.delete(key)
  }
}

/** What each panel needs. Call it while the component is made. */
export function useTimeActs() {
  const api = useProject()
  const view = useView()
  const answer = resource(() => api.call('tae/view/panels', { view: view.view }), {
    outdated: panelOutdated(api.id, () => view.view),
  })
  $effect(() => {
    if (answer.value) void readShown(api, view.view, answer.value)
  })
  return {
    api,
    view,
    answer,
    get panel(): TimeActPanels | undefined {
      return answer.value
    },
    outdated: listOutdated(api.id, () => view.view),
  }
}
export type TimeActs = ReturnType<typeof useTimeActs>

export const run = (done: Promise<unknown>) => void done.catch(report)
