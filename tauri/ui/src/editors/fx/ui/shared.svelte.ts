import { onEvent, platform, resource, useProject, type Event, type ProjectId } from '$lib/api'
import type { Outdated } from '$lib/kit'
import { Job, report, settingsOf, useView } from '$lib/shell'
import type { FxListArgs, FoundFxActions, FxViewInfo, SearchFx } from '../../../bindings/ed-fx/ui_list'
import type { FxClipboard } from '../../../bindings/ed-fx/edits'
import type { Settings } from '../../../bindings/sb-settings/settings'

export const run = (done: Promise<unknown>) => void done.catch(report)
export const copyText = (text: string) => run(platform.writeClipboard(text))

export const settingKeys = [
  'FxEditor_Allow_Automatic_Save',
  'FxEditor_EffectList_Display_Aliases',
  'FxEditor_EffectList_Group_By_Binder',
  'FxEditor_EffectList_Truncate_Aliases',
  'FxEditor_EffectTree_Highlight_Selected',
  'FxEditor_EffectTree_Show_Checks',
  'FxEditor_EffectTree_Show_Summaries',
  'FxEditor_Inspector_Show_Descriptions',
  'FxEditor_Inspector_Show_Raw',
  'FxEditor_Inspector_Show_Unknown',
] as const satisfies readonly (keyof Settings)[]
/** Call it while the component is made. */
export const useSettings = () => settingsOf(settingKeys)
export type FxSettings = ReturnType<typeof useSettings>

/** The name of an effect with its alias, as the menus have it. */
export const nameOf = ({ name, alias }: { name: string; alias: string }) => (alias ? `${name}  ${alias}` : name)

/** What a list shows, but for its view. */
export type Listed = Omit<FxListArgs, 'view'>
const everything: Listed = { text: '', exact: false, filter: 'All', resource: '', openAll: false, toggled: [] }

export class SearchForm {
  action = $state('')
  value = $state('')
  hasRange = $state(false)
  low = $state(0)
  high = $state(1)
  resource = $state(0)
  onlyChanged = $state(false)
  found = $state.raw<FoundFxActions>()
  readonly job = new Job()

  readonly hasQuery = $derived(!!this.action.trim() || !!this.value.trim() || this.resource > 0)
  readonly query = $derived<SearchFx>({
    action: this.action.trim(),
    value: this.value.trim(),
    range: this.hasRange ? [this.low, this.high] : null,
    resource: this.resource,
    onlyChanged: this.onlyChanged,
  })

  clear() {
    this.job.cancel()
    this.job.error = undefined
    this.found = undefined
    this.action = this.value = ''
    this.hasRange = false
    this.resource = 0
  }
}

/** What a project keeps while no panel shows it. */
export class Shared {
  readonly indexing = new Job()
  /** Reads every effect for what starts which and what uses a resource. */
  readonly lookups = new Job()
  readonly check = new Job()
  readonly references = new Job()
  readonly files = new Job()
  readonly search = new SearchForm()
  readonly #lists = $state<Record<number, Listed>>({})
  /** The last jump that a list has followed. */
  readonly followed = new Map<number, number>()
  /** What a menu can paste and add. A menu has to know it when it opens. */
  clipboard = $state.raw<FxClipboard>()
  templates = $state.raw<string[]>([])
  scanning: Promise<unknown> | undefined
  /** The effects are being found, and the panels haven't heard of it yet. */
  isIndexing = false

  listOf(view: number): Listed {
    return this.#lists[view] ?? everything
  }

  change(view: number, change: Partial<Listed>) {
    this.#lists[view] = { ...this.listOf(view), ...change }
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

/** What each panel and tool needs. It lets the effects be found once. Call it while the component is made. */
export function useEffects() {
  const api = useProject()
  const view = useView()
  const shared = sharedOf(api.id)
  const isMine = (event: Event) =>
    event.kind === 'view-changed' &&
    event.project === api.id &&
    event.editor === 'fx' &&
    event.view === view.view &&
    event.change !== 'Closed'
  // An edit can add an effect, whose document nobody knows yet
  const isEdit = (event: Event) => event.kind === 'doc-changed' && event.project === api.id
  const isChange = (event: Event) =>
    isMine(event) || isEdit(event) || (event.kind === 'files-changed' && event.project === api.id)

  const info = resource<FxViewInfo>(
    () => {
      void shared.lookups.round
      return api.call('fx/view/info', { view: view.view })
    },
    { outdated: isChange },
  )
  $effect(() => {
    if (!info.value || info.value.isIndexed || info.value.error || shared.isIndexing) return
    shared.isIndexing = true
    void shared.indexing
      .run((options) => api.startTask('fx/index', undefined, options))
      .then(() => info.refresh())
      .finally(() => (shared.isIndexing = false))
  })

  /** For the filter by resource, Used By, Delete, Change ID and what a slot can have. It runs once. */
  function scan(): Promise<unknown> {
    if (info.value?.isScanned) return Promise.resolve()
    shared.scanning ??= shared.lookups
      .run((options) => api.startTask('fx/lookups/scan', undefined, options))
      .finally(() => (shared.scanning = undefined))
    return shared.scanning
  }

  const outdated = (event: Event): Outdated | undefined => {
    if (event.kind === 'locale-changed' || event.kind === 'settings-changed' || isEdit(event)) return 'list'
    if (isMine(event)) return event.kind === 'view-changed' && event.change === 'Selection' ? 'rows' : 'list'
    return event.kind === 'files-changed' && event.project === api.id ? 'list' : undefined
  }

  /** Shows an effect here, also in the list. */
  const go = (id: number) => run(api.call('fx/view/go', { view: view.view, id, place: null }))

  /** Lists the effects that use a texture or a model. */
  function showUsers(resource: string) {
    shared.change(view.view, { filter: 'UsesResource', resource })
    void scan()
  }

  return { api, view, shared, info, isChange, scan, outdated, go, showUsers }
}
export type Effects = ReturnType<typeof useEffects>
