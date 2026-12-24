import { platform, resource, useProject, type Event, type ProjectApi } from '$lib/api'
import type { Outdated } from '$lib/kit'
import { report, useView } from '$lib/shell'
import type { EmevdSearched, EmevdViewPanel } from '../../../bindings/ed-emevd/ui'

const isOf = (event: Event, project: number, view: number) =>
  event.kind === 'view-changed' &&
  event.project === project &&
  event.editor === 'emevd' &&
  event.view === view &&
  event.change !== 'Closed'

/** Names come from params, texts and aliases, so an edit of any document counts. */
const isChange = (event: Event, project: number) =>
  event.kind === 'locale-changed' ||
  ((event.kind === 'doc-changed' || event.kind === 'files-changed') && event.project === project)

export const panelOutdated =
  (project: number, view: () => number) =>
  (event: Event): boolean =>
    isOf(event, project, view()) || isChange(event, project)

/** As `panelOutdated`, for what doesn't show the selection. */
export const scriptOutdated =
  (project: number, view: () => number) =>
  (event: Event): boolean =>
    (isOf(event, project, view()) && event.kind === 'view-changed' && event.change !== 'Selection') ||
    isChange(event, project)

/** The view keeps what is shown and searched, so its lists have no other arguments. */
export const listOutdated =
  (project: number, view: () => number) =>
  (event: Event): Outdated | undefined => {
    if (isOf(event, project, view())) {
      return event.kind === 'view-changed' && event.change === 'Selection' ? undefined : 'list'
    }
    return isChange(event, project) ? 'list' : undefined
  }

export const run = (done: Promise<unknown>) => void done.catch(report)
export const copyText = (text: string) => run(platform.writeClipboard(text))

/** The files on their way, so that not every panel of a view reads them. */
const opening = new Set<string>()

/** Reads the file that a view shows. A failure comes back as its `problem`. */
async function openShown(api: ProjectApi, view: number, { file }: EmevdViewPanel) {
  if (!file || file.read || file.problem !== null) return
  const key = `${api.id}/${view}/${file.file}`
  if (opening.has(key)) return
  opening.add(key)
  try {
    await api.startTask('emevd/view/open-file', { view }).done
  } catch (error) {
    // The panels show why it can't be read. This is also where a link says that it found nothing
    report(error)
  } finally {
    opening.delete(key)
  }
}

/** What each panel needs. Call it while the component is made. */
export function useEmevd() {
  const api = useProject()
  const view = useView()
  const answer = resource(() => api.call('emevd/view', { view: view.view }), {
    outdated: panelOutdated(api.id, () => view.view),
  })
  $effect(() => {
    if (answer.value) void openShown(api, view.view, answer.value)
  })
  return {
    api,
    view,
    answer,
    get panel(): EmevdViewPanel | undefined {
      return answer.value
    },
    search: (list: EmevdSearched, text: string, exact: boolean) =>
      api.call('emevd/view/search', { view: view.view, list, search: { text, exact } }),
  }
}

/** The instructions and lists of the game. They stay as long as the program runs. */
export function useCatalog(api: ProjectApi) {
  return resource(() => api.call('emevd/catalog'), { outdated: (event) => event.kind === 'locale-changed' })
}
