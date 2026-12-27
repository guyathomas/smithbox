import { onEvent, type ProjectId } from '$lib/api'
import { Job } from '$lib/shell'
import type {
  MapCondition,
  MapEditableField,
  MapMassEditAction,
  MapMassEditFilter,
  MapMassEditStep,
  MapQuery,
  MapQueryCategory,
  MapQueryScope,
  MapSearchMode,
  MapSearchState,
} from '../../../bindings/ed-maptools/query'

const newCondition = (comparison: MapCondition['comparison']): MapCondition => ({
  field: '',
  comparison,
  value: '',
  value2: '',
})

const noFilter = () => ({ search: '', exact: false })

const isBlank = (text: string) => !text.trim()
/** A range can be given by its upper end alone. */
const hasValue = ({ comparison, value, value2 }: MapCondition) =>
  !isBlank(value) || (comparison === 'Between' && !isBlank(value2))

/** What both tools ask of an object. */
class Inputs {
  /** Only for all maps. */
  map = $state('')
  category = $state<MapQueryCategory>('All')
  type = $state('')
  name = $state('')
  exact = $state(false)
  ignoreDummies = $state(false)

  protected get common() {
    const { map, category, type, name, exact, ignoreDummies } = this
    return { map, category, type, name, exact, ignoreDummies }
  }

  clear() {
    this.map = this.type = this.name = ''
    this.category = 'All'
  }
}

/** The inputs of a search, in loaded maps or in all. */
export class SearchForm extends Inputs {
  readonly mode: MapSearchMode
  scope = $state<MapQueryScope>('SelectedMap')
  condition = $state(newCondition('Contains'))
  filter = $state.raw(noFilter())
  readonly job = new Job()

  constructor(mode: MapSearchMode) {
    super()
    this.mode = mode
    if (mode === 'Global') this.scope = 'AllMaps'
  }

  get query(): MapQuery {
    const { common, mode } = this
    return { ...common, map: mode === 'Global' ? common.map : '', ...$state.snapshot(this.condition) }
  }

  get hasQuery(): boolean {
    const { map, type, name, field, category } = this.query
    return hasValue(this.condition) || category !== 'All' || [map, type, name, field].some((text) => !isBlank(text))
  }

  override clear() {
    super.clear()
    this.condition = newCondition(this.condition.comparison)
  }
}

const newStep = (): MapMassEditStep => ({ field: '', operator: 'Set', value: '', value2: '' })

/** The inputs of Mass Edit. */
export class MassEditForm extends Inputs {
  tab = $state<'find' | 'edit'>('find')
  scope = $state<MapQueryScope>('SelectedMap')
  conditions = $state<MapCondition[]>([])
  showMatches = $state(true)
  matchFilter = $state.raw(noFilter())

  action = $state<MapMassEditAction>('Edit')
  steps = $state<MapMassEditStep[]>([newStep()])
  showChanges = $state(true)
  changeFilter = $state.raw(noFilter())
  readonly job = new Job()

  get filter(): MapMassEditFilter {
    const { common, scope } = this
    return {
      ...common,
      map: scope === 'AllMaps' ? common.map : '',
      conditions: $state
        .snapshot(this.conditions)
        .filter(({ field, value, value2 }) => [field, value, value2].some((text) => !isBlank(text))),
    }
  }

  /** Without a field it isn't a step yet. */
  get plan(): MapMassEditStep[] {
    return $state.snapshot(this.steps).filter(({ field }) => field)
  }

  addCondition() {
    this.conditions.push(newCondition('Equals'))
  }

  addStep() {
    this.steps.push(newStep())
  }

  pick(step: MapMassEditStep, field: MapEditableField) {
    if (step.field === field.path) return
    const operator = field.operators.includes(step.operator) ? step.operator : (field.operators[0] ?? 'Set')
    Object.assign(step, { field: field.path, operator, value: '', value2: '' })
  }

  /** Where to look stays, and what to do. */
  override clear() {
    super.clear()
    this.conditions = []
  }

  /** What a search was for, to find the same again (`MsbMassEditTool.LoadQuery`). */
  load({ query, scope }: MapSearchState) {
    const { field, comparison, value, value2, ...common } = query
    Object.assign(this, { ...common, scope, tab: 'find' })
    // Here `Contains` is never about the whole value
    const isWhole = comparison === 'Contains' && query.exact
    const condition = { field, comparison: isWhole ? ('Equals' as const) : comparison, value, value2 }
    this.conditions = !isBlank(field) || hasValue(condition) ? [condition] : []
  }
}

/** What the user wrote and chose for one view. It is there as long as the view is, also while no tool shows it. */
class Forms {
  mode = $state<MapSearchMode>('Local')
  readonly searches = { Local: new SearchForm('Local'), Global: new SearchForm('Global') }
  readonly massEdit = new MassEditForm()
}

const all = new Map<string, Forms>()

export function formsOf(project: ProjectId, view: number): Forms {
  watch()
  const key = `${project}/${view}`
  const forms = all.get(key) ?? new Forms()
  all.set(key, forms)
  return forms
}

let isWatched = false

/** The next view can get the number of one that was closed. */
function watch() {
  if (isWatched) return
  isWatched = true
  onEvent('view-changed', ({ project, editor, view, change }) => {
    if (editor === 'map' && change === 'Closed') all.delete(`${project}/${view}`)
  })
  onEvent('projects-changed', ({ open }) => {
    const isOpen = (key: string) => open.some(({ id }) => key.startsWith(`${id}/`))
    for (const key of [...all.keys()]) if (!isOpen(key)) all.delete(key)
  })
}

/** Whatever order the keys are in: what comes back from Rust has another one. */
const sorted = (value: unknown): unknown => {
  if (Array.isArray(value)) return value.map(sorted)
  if (value === null || typeof value !== 'object') return value
  return Object.entries(value)
    .sort(([a], [b]) => (a < b ? -1 : 1))
    .map(([key, value]) => [key, sorted(value)])
}
export const isSame = (a: unknown, b: unknown) => JSON.stringify(sorted(a)) === JSON.stringify(sorted(b))
