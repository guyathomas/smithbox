import { ApiError, onEvent, type ProjectApi, type ProjectId } from '$lib/api'
import { afterSelecting } from '$lib/kit'
import type {
  MassEditAction,
  MassEditCondition,
  MassEditQuery,
  MassEditScope,
  MassEditStep,
  Script,
} from '../../../bindings/ed-param/ui_mass_edit'

export interface Output {
  text: string
  failed: boolean
}

const noFilter = () => ({ ids: '', name: '', exactName: false, modifiedOnly: false })

export const newCondition = (): MassEditCondition => ({ field: '', comparison: 'Equals', value: '', value2: '' })
export const newStep = (): MassEditStep => ({ field: '', operator: 'Set', value: '', value2: '' })

/** What the user wrote and chose for one view. It is there as long as the view is, also while no panel shows it. */
export class MassEditPage {
  tab = $state('palette')

  /** The script. The panel and the popup have the same one. */
  input = $state('')
  output = $state.raw<Output>()
  running = $state(false)
  showCommands = $state(true)
  commandFilter = $state('')
  commandPage = $state(0)
  showTemplates = $state(true)
  template = $state.raw<Script>()

  /** The script that is written to become a template. */
  draft = $state({ name: '', text: '' })

  structured = $state<'find' | 'edit'>('find')
  scope = $state<MassEditScope>('ActiveParam')
  params = $state.raw<readonly string[]>([])
  filter = $state(noFilter())
  conditions = $state<MassEditCondition[]>([])
  /** The names of the fields that a condition can be about, from when they were listed last. */
  labels = $state.raw(new Map<string, string>())
  showMatches = $state(true)
  matchFilter = $state.raw({ search: '', exact: false })
  action = $state<MassEditAction>('Edit')
  steps = $state<MassEditStep[]>([newStep()])
  showChanges = $state(true)
  changeFilter = $state.raw({ search: '', exact: false })

  get query(): MassEditQuery {
    const conditions = $state.snapshot(this.conditions)
    return { scope: this.scope, params: [...this.params], filter: { ...$state.snapshot(this.filter), conditions } }
  }

  /** Where to look stays, as it is about the param and not about what is looked for. */
  clear() {
    this.filter = noFilter()
    this.conditions = []
  }

  /** Runs a script for the view, or shows what it would do. */
  async run(api: ProjectApi, view: number, how: 'apply' | 'preview', script = this.input) {
    if (this.running) return
    this.running = true
    try {
      const { outcome, text } = await afterSelecting(() => api.call(`param/mass-edit/${how}`, { view, script }))
      this.output = { text, failed: outcome !== 'Success' }
    } catch (error) {
      this.output = { text: ApiError.from(error).message, failed: true }
    } finally {
      this.running = false
    }
  }
}

const pages = new Map<string, MassEditPage>()

export function pageOf(project: ProjectId, view: number): MassEditPage {
  watch()
  const key = `${project}/${view}`
  const page = pages.get(key) ?? new MassEditPage()
  pages.set(key, page)
  return page
}

let isWatched = false

/** The next view can get the number of one that was closed. */
function watch() {
  if (isWatched) return
  isWatched = true
  onEvent('view-changed', ({ project, editor, view, change }) => {
    if (editor === 'param' && change === 'Closed') pages.delete(`${project}/${view}`)
  })
  onEvent('projects-changed', ({ open }) => {
    const isOpen = (key: string) => open.some(({ id }) => key.startsWith(`${id}/`))
    for (const key of [...pages.keys()]) if (!isOpen(key)) pages.delete(key)
  })
}

/** Whether two searches find the same. A condition without a field isn't one yet. */
export function isSameQuery(a: MassEditQuery, b: MassEditQuery): boolean {
  const what = ({ scope, params, filter }: MassEditQuery) => [
    scope,
    scope === 'ChosenParams' ? [...params].sort() : [],
    [filter.ids, filter.name, filter.exactName, filter.modifiedOnly],
    filter.conditions
      .filter(({ field }) => field)
      .map(({ field, comparison, value, value2 }) => [field, comparison, value, comparison === 'Between' && value2]),
  ]
  return JSON.stringify(what(a)) === JSON.stringify(what(b))
}

export function isSameSteps(a: readonly MassEditStep[], b: readonly MassEditStep[]): boolean {
  const what = (steps: readonly MassEditStep[]) =>
    steps.map(({ field, operator, value, value2 }) => [field, operator, value, value2])
  return JSON.stringify(what(a)) === JSON.stringify(what(b))
}
