import { SvelteMap } from 'svelte/reactivity'
import { ApiError, onEvent, platform, resource, useProject, type Event, type ProjectId } from '$lib/api'
import type { Outdated } from '$lib/kit'
import { Job, report, useView } from '$lib/shell'
import type { CheckResults, CheckScope, MaterialQuery, SearchResults } from '../../../bindings/ed-material/analysis'
import type { MaterialViewState, PropertySearch, PropertySection } from '../../../bindings/ed-material/edit'
import type { TextureIndexState, TextureState, UsageState } from '../../../bindings/ed-material/scans'

export const run = (done: Promise<unknown>) => void done.catch(report)
export const copyText = (text: string) => run(platform.writeClipboard(text))
/** For what isn't done, and why. */
export const refuse = (message: string) => report(new ApiError({ code: 'Refused', message, details: null }))

const isOf = (event: Event, project: number, view?: number) =>
  event.kind === 'view-changed' &&
  event.project === project &&
  event.editor === 'material' &&
  (view === undefined || event.view === view) &&
  event.change !== 'Closed'

const isChanged = (event: Event, project: number, docs: number[] | undefined): boolean =>
  event.kind === 'doc-changed' && event.project === project && (!docs || event.docs.some((doc) => docs.includes(doc)))

/** For the lists of a view: Rust keeps what is shown and searched, and some settings decide it too. */
export const listOutdated =
  (project: number, view: () => number) =>
  (event: Event, docs: number[]): Outdated | undefined => {
    if (isOf(event, project, view()))
      return event.kind === 'view-changed' && event.change === 'Selection' ? 'rows' : 'list'
    // The marks of what is unsaved
    if (event.kind === 'files-changed' && event.project === project) return 'rows'
    return event.kind === 'settings-changed' || isChanged(event, project, docs) ? 'list' : undefined
  }

/** What was typed in Search, and what it found. */
export class SearchForm {
  static blank = (): MaterialQuery => ({
    material: '',
    shader: '',
    entry: '',
    value: '',
    path: '',
    comparison: 'contains',
    exact: false,
  })

  scope = $state<'All' | 'Binder'>('All')
  query = $state<MaterialQuery>(SearchForm.blank())
  operation = $state<'set' | 'add' | 'multiply'>('set')
  value = $state('')
  find = $state('')
  replace = $state('')
  /** Whether the search was for entries: only those can be edited together. */
  found = $state.raw<SearchResults & { ofEntries: boolean }>()
  message = $state('')
  readonly job = new Job<SearchResults>()
}

export class CheckForm {
  scope = $state<CheckScope['kind']>('unsaved')
  results = $state.raw<CheckResults>()
  readonly job = new Job<CheckResults>()
}

/** What a project keeps while no panel shows it. */
export class Shared {
  readonly usageScan = new Job<UsageState>()
  readonly textureScan = new Job<TextureIndexState>()
  /** What is known of the textures on screen, by name. */
  readonly textures = new SvelteMap<string, TextureState>()
  /** Goes up when a picture has to be read again. */
  readonly reloads = new SvelteMap<string, number>()
  readonly searches = new Map<number, SearchForm>()
  readonly checks = new CheckForm()

  searchOf(view: number): SearchForm {
    const known = this.searches.get(view) ?? new SearchForm()
    this.searches.set(view, known)
    return known
  }
}

const shared = new Map<ProjectId, Shared>()
let isWatched = false

export function sharedOf(project: ProjectId): Shared {
  if (!isWatched) {
    isWatched = true
    onEvent('projects-changed', ({ open }) => {
      for (const id of [...shared.keys()]) if (!open.some((project) => project.id === id)) shared.delete(id)
    })
  }
  const known = shared.get(project) ?? new Shared()
  shared.set(project, known)
  return known
}

/** What each panel and tool needs. Call it while the component is made. */
export function useMaterials() {
  const api = useProject()
  const view = useView()
  const answer = resource(() => api.call('material/view/state', { view: view.view }), {
    outdated: (event, value) => isOf(event, api.id, view.view) || isChanged(event, api.id, value?.docs),
  })
  const ofView = () => ({ view: view.view })
  return {
    api,
    view,
    answer,
    shared: sharedOf(api.id),
    get panel(): MaterialViewState | undefined {
      return answer.value
    },
    ofView,
    outdated: listOutdated(api.id, () => view.view),
    /** After an edit of the material or a scan. For answers about the selected material. */
    isOutdated: (event: Event, value: { docs: number[] } | undefined) =>
      isOf(event, api.id, view.view) || isChanged(event, api.id, value?.docs),
    /** How old the scan of the textures is. Call it while the component is made. */
    textureScan: () => resource(() => api.call('material/textures'), { outdated: (event) => isOf(event, api.id) }),
    /** Both grids search for what a problem or a result is about: it can be in either. */
    search: (section: PropertySection | null, search: PropertySearch) =>
      api.call('material/view/search', { ...ofView(), section, ...search }),
    /** Shows a material, and searches its properties for an entry of it. */
    async show(file: number, target: string | null) {
      await api.call('material/view/select-file', { ...ofView(), file })
      if (target) await api.call('material/view/search', { ...ofView(), section: null, text: target, exact: false })
    },
  }
}
export type Materials = ReturnType<typeof useMaterials>

/** A finished scan changes every view. */
export const isScanEvent = (event: Event, project: number) => isOf(event, project)
