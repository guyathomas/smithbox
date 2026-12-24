import { onEvent, type ProjectId } from '$lib/api'
import { Job } from '$lib/shell'
import type {
  GparamCondition,
  GparamLevel,
  GparamMassEditAction,
  GparamMassEditQuery,
  GparamMassEditStep,
  GparamMassEditTarget,
  GparamPlannedEdit,
  GparamQuery,
  GparamScope,
  GparamSearchMode,
  GparamStepField,
  GparamStepOperator,
} from '../../../bindings/ed-gparam/search_massedit'
import { operators, scopes, type SearchScope } from './texts'

export const newCondition = (): GparamCondition => ({ part: 'Value', comparison: 'Contains', value: '', value2: '' })

const noFilter = () => ({ search: '', exact: false })

const isBlank = (text: string) => !text.trim()
/** A range can be given by its upper end alone. */
const hasValue = ({ comparison, value, value2 }: GparamCondition) =>
  !isBlank(value) || (comparison === 'Between' && !isBlank(value2))

/** The inputs of a search, in the file of the view or in all. */
export class SearchForm {
  readonly mode: GparamSearchMode
  scope = $state<SearchScope>('SelectedFile')
  file = $state('')
  group = $state('')
  field = $state('')
  value = $state(newCondition())
  exact = $state(false)
  /** Lists only the first result of each value. */
  unique = $state(false)
  filter = $state.raw(noFilter())
  readonly job = new Job()

  constructor(mode: GparamSearchMode) {
    this.mode = mode
  }

  get query(): GparamQuery {
    const { mode, file, group, field, exact } = this
    return { file: mode === 'Global' ? file : '', group, field, value: $state.snapshot(this.value), exact }
  }

  get hasQuery(): boolean {
    const { file, group, field, value } = this.query
    return hasValue(value) || ![file, group, field].every(isBlank)
  }

  clear() {
    this.file = this.group = this.field = this.value.value = this.value.value2 = ''
  }

  /** Looks for a value by its ID (`TargetValue`). */
  targetValue(group: string, field: string, id: string) {
    Object.assign(this, { group, field })
    this.value = { part: 'ID', comparison: 'Equals', value: id, value2: '' }
  }
}

/** A step as it is being written: without a field it isn't one yet. */
export interface StepInput {
  field: GparamStepField | null
  operator: GparamStepOperator
  value: string
}
const newStep = (): StepInput => ({ field: null, operator: 'Set', value: '' })

/** Only a value can be toggled, and not an ID or a time. */
export const operatorsOf = (field: GparamStepField): GparamStepOperator[] => {
  const all = Object.keys(operators) as GparamStepOperator[]
  return field === 'ID' || field === 'TimeOfDay' ? all.filter((operator) => operator !== 'Toggle') : all
}

const allScopes = Object.keys(scopes) as GparamScope[]
/** Groups can't be looked for in one, and fields neither. */
export const scopesOf = (target: GparamMassEditTarget): GparamScope[] =>
  allScopes.slice({ Values: 0, Fields: 2, Groups: 3 }[target])

/** The inputs of Mass Edit. */
export class MassEditForm {
  tab = $state<'find' | 'edit'>('find')
  target = $state<GparamMassEditTarget>('Values')
  scope = $state<GparamScope>('SelectedFile')
  file = $state('')
  group = $state('')
  field = $state('')
  conditions = $state<GparamCondition[]>([newCondition()])
  exact = $state(false)
  showMatches = $state(true)
  matchFilter = $state.raw(noFilter())

  action = $state<GparamMassEditAction>('Edit')
  steps = $state<StepInput[]>([newStep()])
  offset = $state('1')
  showChanges = $state(true)
  changeFilter = $state.raw(noFilter())
  readonly job = new Job()

  /** What is left out isn't asked for: the scope says it already, or the target has none. */
  readonly has = $derived({
    file: this.scope === 'AllFiles',
    group: this.scope === 'AllFiles' || this.scope === 'SelectedFile',
    field: !['SelectedField', 'SelectedValues'].includes(this.scope) && this.target !== 'Groups',
    conditions: this.target === 'Values',
  })

  get query(): GparamMassEditQuery {
    const { has, target, scope, file, group, field, exact } = this
    return {
      target,
      scope,
      file: has.file ? file : '',
      group: has.group ? group : '',
      field: has.field ? field : '',
      conditions: has.conditions ? $state.snapshot(this.conditions).filter(hasValue) : [],
      exact,
    }
  }

  /** What to do with the values that were found. */
  get edit(): GparamPlannedEdit {
    if (this.action === 'Duplicate') return { kind: 'Duplicate', offset: this.offset }
    const steps = $state.snapshot(this.steps)
    return { kind: 'Edit', steps: steps.filter((step): step is GparamMassEditStep => step.field !== null) }
  }

  addStep() {
    this.steps.push(newStep())
  }

  /** The scope becomes the next one that can have it. */
  setTarget(target: GparamMassEditTarget) {
    this.target = target
    this.#widen(this.scope)
  }

  #widen(scope: GparamScope) {
    const possible = scopesOf(this.target)
    this.scope = possible.find((other) => other === scope) ?? possible[0] ?? 'AllFiles'
  }

  /** Where to look stays, and what to do. */
  clear() {
    this.file = this.group = this.field = ''
    this.conditions = [newCondition()]
  }

  /** What a search was for, to find the same again (`GparamMassEditTool.LoadQuery`). */
  load({ file, group, field, value, exact }: GparamQuery, level: GparamLevel, scope: GparamScope) {
    this.target = level === 'Group' ? 'Groups' : level === 'Field' ? 'Fields' : 'Values'
    this.#widen(scope)
    Object.assign(this, { file, group, field, exact })
    const isWhole = value.comparison === 'Contains' && exact
    this.conditions = [
      hasValue(value) ? { ...value, comparison: isWhole ? 'Equals' : value.comparison } : newCondition(),
    ]
    this.tab = 'find'
  }
}

/** What the user wrote and chose for one view. It is there as long as the view is, also while no tool shows it. */
class Forms {
  mode = $state<GparamSearchMode>('Local')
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
    if (editor === 'gparam' && change === 'Closed') all.delete(`${project}/${view}`)
  })
  onEvent('projects-changed', ({ open }) => {
    const isOpen = (key: string) => open.some(({ id }) => key.startsWith(`${id}/`))
    for (const key of [...all.keys()]) if (!isOpen(key)) all.delete(key)
  })
}

export const isSame = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b)
