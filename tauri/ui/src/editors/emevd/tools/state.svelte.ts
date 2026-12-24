import { SvelteMap, SvelteSet } from 'svelte/reactivity'
import { onEvent, type ProjectApi, type ProjectId } from '$lib/api'
import { t } from '$lib/kit'
import { Job, openTool } from '$lib/shell'
import type { EmevdFill, EmevdMassEdit, EmevdScope, OnlyEmevdEntities } from '../../../bindings/ed-emevd/tools'
import type { EmevdViewPanel } from '../../../bindings/ed-emevd/ui'
import { wholeOf } from '../ui/format'

/** What the user wrote and chose for one view. It is there as long as the view is, also while no tool shows it. */
export class Forms {
  search = $state({ value: '', instruction: '', matchFloats: false, scope: 'File' as EmevdScope })
  readonly searching = new Job()

  massEdit = $state({
    from: '',
    to: '',
    role: null as EmevdMassEdit['role'],
    param: '',
    instruction: '',
    callTargets: false,
    add: false,
    number: '',
    scope: 'File' as EmevdScope,
  })
  readonly massEditing = new Job()

  readonly calling = new Job()

  palette = $state({ text: '', exact: false })
  /** The classes that are open. */
  readonly open = new SvelteSet<number>()

  problems = $state({ text: '', exact: false })

  templates = $state({
    text: '',
    exact: false,
    /** The template that is shown. */
    chosen: null as number | null,
    onlyEntities: true,
    only: 'All' as OnlyEmevdEntities,
    perCopy: false,
    /** For the next one that is saved. */
    name: '',
  })
  /** What is written in the fields of each template, when it isn't what they start with. */
  readonly fills = new SvelteMap<number, EmevdFill[]>()
  /** The categories that are open. */
  readonly openTemplates = new SvelteSet<string>()
  readonly templating = new Job()
}

const forms = new Map<string, Forms>()

export function formsOf(project: ProjectId, view: number): Forms {
  watch()
  const key = `${project}/${view}`
  const known = forms.get(key) ?? new Forms()
  forms.set(key, known)
  return known
}

let isWatched = false

/** The next view can get the number of one that was closed. */
function watch() {
  if (isWatched) return
  isWatched = true
  onEvent('view-changed', ({ project, editor, view, change }) => {
    if (editor === 'emevd' && change === 'Closed') forms.delete(`${project}/${view}`)
  })
  onEvent('projects-changed', ({ open }) => {
    const isOpen = (project: number) => open.some(({ id }) => id === project)
    for (const key of [...forms.keys()]) if (!isOpen(Number(key.split('/')[0]))) forms.delete(key)
  })
}

export const isSame = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b)

export const hasScope = (scope: EmevdScope, panel: EmevdViewPanel | undefined) =>
  scope === 'AllFiles' || (scope === 'File' ? !!panel?.file : panel != null && panel.event !== null)

/** Why a text that isn't empty can't be used as a number. */
export const numberError = (text: string) =>
  text.trim() && wholeOf(text) === undefined ? t('EMEVD_SearchTool_Value_Invalid', text) : undefined

/** Starts the search with what is in the form. False when there is nothing to look for. */
export function startSearch(api: ProjectApi, view: number): boolean {
  const form = formsOf(api.id, view)
  const { value, instruction, matchFloats, scope } = form.search
  if (numberError(value) || !(value.trim() || instruction.trim())) return false
  const query = { value: wholeOf(value) ?? null, instruction: instruction.trim(), matchFloats, scope }
  void form.searching.run((options) => api.startTask('emevd/search/run', { view, query }, options))
  return true
}

/** Shows the search and looks for a value in all files (`SearchValue`). */
export function searchValue(api: ProjectApi, view: number, value: string) {
  Object.assign(formsOf(api.id, view).search, { value, instruction: '', scope: 'AllFiles' })
  openTool('emevd/search')
  startSearch(api, view)
}
