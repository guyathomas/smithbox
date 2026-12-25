import { onEvent, type ProjectId } from '$lib/api'
import { Job } from '$lib/shell'
import type { Comparison, FindScope, SearchQuery } from '../../../bindings/ed-tae/tae_edit'
import { MassEditForm } from './mass-edit/state.svelte'

type Mode = 'Local' | 'Global'

/** The inputs of a search, in the source of the view or in all. */
export class SearchForm {
  readonly mode: Mode
  scope = $state<'CurrentTimeAct' | 'CurrentSource'>('CurrentTimeAct')
  animation = $state('')
  event = $state('')
  field = $state('')
  comparison = $state<Comparison>('Contains')
  value = $state('')
  value2 = $state('')
  exact = $state(false)
  filter = $state.raw({ text: '', exact: false })
  /** What the results are of. */
  asked = $state.raw<{ scope: FindScope; query: SearchQuery }>()
  readonly job = new Job()

  constructor(mode: Mode) {
    this.mode = mode
  }

  get query(): SearchQuery {
    const { animation, event, field, comparison, value, value2, exact } = this
    return { animation, event, field, comparison, value, value2, exact }
  }

  /** A range can be given by its upper end alone. */
  get hasQuery(): boolean {
    const { animation, event, field, comparison, value, value2 } = this
    return [animation, event, field, value, comparison === 'Between' ? value2 : ''].some((text) => text.trim())
  }

  clear() {
    this.animation = this.event = this.field = this.value = this.value2 = ''
  }
}

/** What the user wrote for one view. It is there as long as the view is, also while no tool shows it. */
class Forms {
  mode = $state<Mode>('Local')
  readonly searches = { Local: new SearchForm('Local'), Global: new SearchForm('Global') }
  readonly massEdit = new MassEditForm()
}

const all = new Map<string, Forms>()
let isWatched = false

export function formsOf(project: ProjectId, view: number): Forms {
  watch()
  const key = `${project}/${view}`
  const forms = all.get(key) ?? new Forms()
  all.set(key, forms)
  return forms
}

/** The next view can get the number of one that was closed. */
function watch() {
  if (isWatched) return
  isWatched = true
  onEvent('view-changed', ({ project, editor, view, change }) => {
    if (editor === 'tae' && change === 'Closed') all.delete(`${project}/${view}`)
  })
  onEvent('projects-changed', ({ open }) => {
    for (const key of [...all.keys()]) if (!open.some(({ id }) => key.startsWith(`${id}/`))) all.delete(key)
  })
}
