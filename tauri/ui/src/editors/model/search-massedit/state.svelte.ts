import { onEvent, type ProjectId } from '$lib/api'
import { Job } from '$lib/shell'
import type {
  ModelCondition,
  ModelEditableField,
  ModelFoundKind,
  ModelMassEditAction,
  ModelMassEditQuery,
  ModelMassEditStep,
  ModelQuery,
  ModelScope,
  ModelSearchMode,
  ModelSearchState,
} from '../../../bindings/ed-model/search_massedit'
import type { ModelList } from '../../../bindings/ed-model/ui_lists'
import type { SearchScope } from './texts'

export const newCondition = (): ModelCondition => ({ field: '', comparison: 'Contains', value: '', value2: '' })

const noFilter = () => ({ search: '', exact: false })

const isBlank = (text: string) => !text.trim()
/** A field alone is enough. A range can be given by its upper end alone. */
const hasAny = ({ field, comparison, value, value2 }: ModelCondition) =>
  !isBlank(field) || !isBlank(value) || (comparison === 'Between' && !isBlank(value2))

/** The inputs of a search, in the model of the view or in all. */
export class SearchForm {
  readonly mode: ModelSearchMode
  scope = $state<SearchScope>('CurrentModel')
  list = $state<ModelList | null>(null)
  model = $state('')
  object = $state('')
  field = $state(newCondition())
  exact = $state(false)
  filter = $state.raw(noFilter())
  readonly job = new Job()

  constructor(mode: ModelSearchMode) {
    this.mode = mode
  }

  /** Of the one model that is shown the name isn't asked for. */
  get hasModel(): boolean {
    return this.mode === 'Global' || this.scope === 'CurrentFile'
  }

  get query(): ModelQuery {
    const { hasModel, model, object, field, exact } = this
    return { model: hasModel ? model : '', object, field: $state.snapshot(field), exact }
  }

  get hasQuery(): boolean {
    const { model, object, field } = this.query
    return hasAny(field) || !isBlank(model) || !isBlank(object)
  }

  clear() {
    this.model = this.object = ''
    this.field = { ...newCondition(), comparison: this.field.comparison }
  }
}

const newStep = (): ModelMassEditStep => ({ field: '', operator: 'Set', value: '', value2: '' })

/** The inputs of Mass Edit. */
export class MassEditForm {
  tab = $state<'find' | 'edit'>('find')
  scope = $state<ModelScope>('CurrentModel')
  list = $state<ModelList | null>(null)
  model = $state('')
  kind = $state<ModelFoundKind | null>(null)
  object = $state('')
  conditions = $state<ModelCondition[]>([newCondition()])
  exact = $state(false)
  showMatches = $state(true)
  matchFilter = $state.raw(noFilter())

  action = $state<ModelMassEditAction>('Edit')
  steps = $state<ModelMassEditStep[]>([newStep()])
  showChanges = $state(true)
  changeFilter = $state.raw(noFilter())
  readonly job = new Job()

  get hasModel(): boolean {
    return this.scope === 'CurrentFile' || this.scope === 'AllModels'
  }

  get query(): ModelMassEditQuery {
    const { hasModel, scope, list, model, kind, object, exact } = this
    return {
      scope,
      list: scope === 'AllModels' ? list : null,
      model: hasModel ? model : '',
      kind,
      object,
      conditions: $state.snapshot(this.conditions).filter(hasAny),
      exact,
    }
  }

  /** Without a field it isn't a step yet. */
  get plan(): ModelMassEditStep[] {
    return $state.snapshot(this.steps).filter(({ field }) => field)
  }

  addStep() {
    this.steps.push(newStep())
  }

  pick(step: ModelMassEditStep, field: ModelEditableField, before: ModelEditableField | undefined) {
    if (step.field === field.path) return
    const operator = field.operators.includes(step.operator) ? step.operator : (field.operators[0] ?? 'Set')
    const isLike = before?.kind === field.kind && before.type === field.type
    Object.assign(step, { field: field.path, operator, ...(isLike ? {} : { value: '', value2: '' }) })
  }

  /** Where to look stays, and what to do. */
  clear() {
    this.model = this.object = ''
    this.kind = null
    this.conditions = [newCondition()]
  }

  /** What a search was for, to find the same again (`ModelMassEditTool.LoadQuery`). */
  load({ query, scope, list }: ModelSearchState) {
    const { model, object, field, exact } = query
    Object.assign(this, { scope, list, model, kind: null, object, exact, tab: 'find' })
    // Here `Contains` is never about the whole value
    const isWhole = field.comparison === 'Contains' && exact && !isBlank(field.value)
    this.conditions = [{ ...field, comparison: isWhole ? 'Equals' : field.comparison }]
  }
}

/** What the user wrote and chose for one view. It is there as long as the view is, also while no tool shows it. */
class Forms {
  mode = $state<ModelSearchMode>('Local')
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
    if (editor === 'model' && change === 'Closed') all.delete(`${project}/${view}`)
  })
  onEvent('projects-changed', ({ open }) => {
    const isOpen = (key: string) => open.some(({ id }) => key.startsWith(`${id}/`))
    for (const key of [...all.keys()]) if (!isOpen(key)) all.delete(key)
  })
}

export const isSame = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b)
