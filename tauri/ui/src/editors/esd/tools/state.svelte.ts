import { SvelteSet } from 'svelte/reactivity'
import { onEvent, type ProjectApi, type ProjectId } from '$lib/api'
import { Job, openTool } from '$lib/shell'
import type { NewEsdCommand, NewEsdExpression } from '../../../bindings/ed-esd/ui'

export type PaletteGroup = 'Commands' | 'Calls' | 'Functions' | 'Operators' | 'Values'

/** What the user wrote and chose for one view. It is there as long as the view is, also while no tool shows it. */
export class Forms {
  search = $state({ value: '', flagsOnly: true, allFiles: true })
  readonly searching = new Job()

  palette = $state({ text: '', exact: false })
  readonly open = new SvelteSet<PaletteGroup>()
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
    if (editor === 'esd' && change === 'Closed') forms.delete(`${project}/${view}`)
  })
  onEvent('projects-changed', ({ open }) => {
    const isOpen = (project: number) => open.some(({ id }) => id === project)
    for (const key of [...forms.keys()]) if (!isOpen(Number(key.split('/')[0]))) forms.delete(key)
  })
}

export const isNumber = (text: string) => /^\s*-?\d+\s*$/.test(text)

/** Starts the search with what is in the form, if that is a number. */
export function startSearch(api: ProjectApi, view: number) {
  const form = formsOf(api.id, view)
  const { value, flagsOnly, allFiles } = form.search
  if (!isNumber(value)) return
  void form.searching.run((options) =>
    api.startTask('esd/search/run', { view, value: value.trim(), flagsOnly, allFiles }, options),
  )
}

/** Shows the search and looks for an event flag in all files (`SearchValue`). */
export function searchValue(api: ProjectApi, view: number, value: string) {
  Object.assign(formsOf(api.id, view).search, { value, flagsOnly: true, allFiles: true })
  openTool('esd/search')
  startSearch(api, view)
}

/** What the palette drags. */
export type Dragged = { command: NewEsdCommand } | { expression: NewEsdExpression }
export const isCommand = (data: unknown): data is { command: NewEsdCommand } =>
  typeof data === 'object' && data !== null && 'command' in data
export const isExpression = (data: unknown): data is { expression: NewEsdExpression } =>
  typeof data === 'object' && data !== null && 'expression' in data
