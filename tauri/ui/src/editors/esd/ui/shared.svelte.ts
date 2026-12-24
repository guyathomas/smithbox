import { platform, resource, useProject, type DocId, type Event, type ProjectApi } from '$lib/api'
import type { Outdated } from '$lib/kit'
import { navigate, report, useView } from '$lib/shell'
import type { EsdBlockAt, EsdBlockEdit, EsdRoleLink, EsdSearched, EsdViewPanel } from '../../../bindings/ed-esd/ui'
import { searchValue } from '../tools/state.svelte'

const isOf = (event: Event, project: number, view: number) =>
  event.kind === 'view-changed' &&
  event.project === project &&
  event.editor === 'esd' &&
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

/** As `panelOutdated`, for what doesn't show the selected block. */
export const statesOutdated =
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

/** The containers on their way, so that not every panel of a view reads them. */
const opening = new Set<string>()

/** Reads the container that a view shows. A failure comes back as its `problem`. */
async function openShown(api: ProjectApi, view: number, { container }: EsdViewPanel) {
  if (!container || container.read || container.problem !== null) return
  const key = `${api.id}/${view}/${container.container}`
  if (opening.has(key)) return
  opening.add(key)
  try {
    await api.startTask('esd/view/open-container', { view }).done
  } catch (error) {
    // The panels show why it can't be read. This is also where a link says that it found nothing
    report(error)
  } finally {
    opening.delete(key)
  }
}

/** Reads a binder whose files the list shows. The list says why it can't be read. */
export const openContainer = (api: ProjectApi, container: DocId) =>
  void api.startTask('esd/open', { container }).done.catch(() => {})

/** What each panel needs. Call it while the component is made. */
export function useEsd() {
  const api = useProject()
  const view = useView()
  const answer = resource(() => api.call('esd/view', { view: view.view }), {
    outdated: panelOutdated(api.id, () => view.view),
  })
  $effect(() => {
    if (answer.value) void openShown(api, view.view, answer.value)
  })
  return {
    api,
    view,
    answer,
    get panel(): EsdViewPanel | undefined {
      return answer.value
    },
    search: (list: EsdSearched, text: string, exact: boolean) =>
      api.call('esd/view/search', { view: view.view, list, search: { text, exact } }),
    /** Null for the selected block. */
    edit: (block: EsdBlockAt | null, edit: EsdBlockEdit) =>
      api.call('esd/block/edit', { view: view.view, block, edit }),
    select: (block: EsdBlockAt | null) => api.call('esd/view/select', { view: view.view, block }),
    goState: (state: string) => api.call('esd/view/go-state', { view: view.view, state }),
    goMachine: (machine: string) => api.call('esd/view/go-machine', { view: view.view, machine }),
  }
}
export type Esd = ReturnType<typeof useEsd>

/** The states and machines that transitions and calls can lead to. */
export const useChoices = ({ api, view }: Esd) =>
  resource(() => api.call('esd/choices', { view: view.view }), { outdated: statesOutdated(api.id, () => view.view) })

/** The commands and functions for the file that the view shows. */
export const useCatalog = (esd: Esd) => {
  const { api, view } = esd
  const file = $derived(esd.panel?.file?.file)
  return resource(
    () => {
      void file
      return api.call('esd/catalog', { view: view.view })
    },
    { outdated: (event) => event.kind === 'locale-changed' },
  )
}

/** Goes where a value leads. */
export async function follow({ api, view, goMachine }: Esd, { to }: EsdRoleLink) {
  if (to.kind === 'Machine') await goMachine(to.machine)
  else if (to.kind === 'Search') searchValue(api, view.view, to.value)
  else for (const command of to.commands) await navigate(command, api.id)
}
