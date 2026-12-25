import { onEvent, type ProjectApi, type ProjectId } from '$lib/api'
import { Job, openTool } from '$lib/shell'

const empty = {
  text: '',
  binder: '',
  matchCase: false,
  wholeWord: false,
  regex: false,
  battle: true,
  logic: true,
  common: true,
  other: true,
}

/** What the user wrote in the tools of a project, also while no tool shows it. */
export class Forms {
  search = $state({ ...empty })
  readonly searching = new Job()
  /** Of the results. */
  found = $state({ text: '', exact: false })

  outline = $state({
    page: 'definitions' as 'definitions' | 'effects' | 'animations',
    text: '',
    exact: false,
    withValues: false,
  })
}

const forms = new Map<ProjectId, Forms>()
let isWatched = false

export function formsOf(project: ProjectId): Forms {
  if (!isWatched) {
    isWatched = true
    onEvent('projects-changed', ({ open }) => {
      for (const id of [...forms.keys()]) if (!open.some((project) => project.id === id)) forms.delete(id)
    })
  }
  const known = forms.get(project) ?? new Forms()
  forms.set(project, known)
  return known
}

export function startSearch(api: ProjectApi) {
  const { search, searching } = formsOf(api.id)
  if (!search.text) return
  const asked = $state.snapshot(search)
  void searching.run((options) => api.startTask('lua/search/run', asked, options))
}

/** Shows the search and looks for a word of a script, as it is written (`LuaGlobalSearch.SearchFor`). */
export function searchFor(api: ProjectApi, text: string) {
  Object.assign(formsOf(api.id).search, { text, wholeWord: true, matchCase: true, regex: false })
  openTool('lua/search')
  startSearch(api)
}
