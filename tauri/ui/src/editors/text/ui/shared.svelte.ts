import { callApp, platform, resource, useProject, type Event, type HistoryId, type ProjectApi } from '$lib/api'
import { afterSelecting, confirm, t, type Outdated } from '$lib/kit'
import { report, useView } from '$lib/shell'
import type { TextPanel, TextSearched } from '../../../bindings/ed-text/ui'
import type { Settings } from '../../../bindings/sb-settings/settings'

const isOf = (event: Event, project: number, view: number) =>
  event.kind === 'view-changed' &&
  event.project === project &&
  event.editor === 'text' &&
  event.view === view &&
  event.change !== 'Closed'

/** What the panels show beside the list of entries. An answer without documents is about all of them. */
export const panelOutdated =
  (project: number, view: () => number) =>
  (event: Event, value: { docs?: number[] | null } | null | undefined): boolean =>
    isOf(event, project, view()) ||
    event.kind === 'settings-changed' ||
    event.kind === 'locale-changed' ||
    // The mark of an unsaved file
    (event.kind === 'files-changed' && event.project === project) ||
    (event.kind === 'doc-changed' &&
      event.project === project &&
      (!value?.docs || event.docs.some((doc) => value.docs?.includes(doc))))

/** The view keeps what is shown and searched, so the list has no other arguments and is made anew when that changes. */
export const listOutdated =
  (project: number, view: () => number) =>
  (event: Event, docs: number[]): Outdated | undefined => {
    if (isOf(event, project, view())) {
      return event.kind === 'view-changed' && event.change === 'Selection' ? 'rows' : 'list'
    }
    if (event.kind === 'settings-changed' || event.kind === 'locale-changed') return 'list'
    if (event.kind !== 'doc-changed' || event.project !== project) return undefined
    return event.docs.some((doc) => docs.includes(doc)) ? 'list' : undefined
  }

/** The containers on their way, so that not every panel of a view reads them. */
const opening = new Set<string>()

/** Reads the container that a view shows. A failure comes back as its `problem`. */
export async function openShown(api: ProjectApi, view: number, { container }: TextPanel) {
  if (!container || container.read || container.problem !== null) return
  const key = `${api.id}/${view}/${container.container}`
  if (opening.has(key)) return
  opening.add(key)
  try {
    await api.startTask('text/view/open-container', { view }).done
  } catch (error) {
    // The panels show why it can't be read. This is also where a link says that it found nothing
    report(error)
  } finally {
    opening.delete(key)
  }
}

/** What each panel needs. Call it while the component is made. */
export function useText() {
  const api = useProject()
  const view = useView()
  const answer = resource(() => api.call('text/view', { view: view.view }), {
    outdated: panelOutdated(api.id, () => view.view),
  })
  $effect(() => {
    if (answer.value) void openShown(api, view.view, answer.value)
  })
  return {
    api,
    view,
    answer,
    get panel(): TextPanel | undefined {
      return answer.value
    },
    /** For answers about this view. */
    outdated: panelOutdated(api.id, () => view.view),
    search: (list: TextSearched, text: string, exact: boolean) =>
      api.call('text/view/search', { view: view.view, list, search: { text, exact } }),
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
/** For what is about the selected entries. */
export const onSelected = (act: () => Promise<unknown>) => run(afterSelecting(act))

/** Asks before it undoes every step of a view. */
export async function undoAll(api: ProjectApi, history: HistoryId) {
  const { undo } = await api.call('edit/steps', history)
  const oldest = undo.at(-1)
  if (!oldest) return
  const title = t('EDITOR_Menubar_Action_Undo_All')
  if (await confirm({ title, text: t('TEXT_Undo_All_Prompt', undo.length), accept: title, danger: true })) {
    await api.call('edit/undo-to', { ...history, step: oldest.id })
  }
}
