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

type ReadTarget = Pick<TimeActPanels, 'source' | 'readRequest'>

/** A pending copy can require a read even while the same unrelated source remains visible. */
const changed = (before: ReadTarget, now: ReadTarget) =>
  before.source !== now.source || (now.readRequest !== undefined && now.readRequest !== before.readRequest)

/** All panels of a view share one read. Repeated updates for a failed source must not start a retry loop. */
const reading = new Map<string, ReadTarget & { refresh: Set<() => void> }>()
const failed = new Map<string, ReadTarget>()

/** Reads the source that a view shows, and follows the links that waited for it. */
async function readShown(api: ProjectApi, view: number, panel: TimeActPanels, refresh: () => void) {
  const key = `${api.id}/${view}`
  const previous = failed.get(key)
  if (previous && (!panel.isWaiting || changed(previous, panel))) failed.delete(key)
  if (!panel.isWaiting || failed.has(key)) return
  const active = reading.get(key)
  if (active) {
    // The backend may already have picked up the new link, so check again before starting another read.
    if (changed(active, panel)) active.refresh.add(refresh)
    return
  }
  const target = { source: panel.source, readRequest: panel.readRequest }
  const next = new Set<() => void>()
  reading.set(key, { ...target, refresh: next })
  try {
    await api.startTask('tae/view/read', { view }).done
  } catch (error) {
    failed.set(key, target)
    report(error)
  } finally {
    reading.delete(key)
    for (const update of next) update()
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
    if (answer.value) void readShown(api, view.view, answer.value, answer.refresh)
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
