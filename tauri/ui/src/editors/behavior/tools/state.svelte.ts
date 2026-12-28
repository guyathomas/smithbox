/** What the user wrote and chose in the tools of a view. It is there as long as the view is, also while no tool shows it. */
import { onEvent, type ProjectId } from '$lib/api'
import { MergeForm } from '../merge/form.svelte'
import { Job } from '$lib/shell'
import type {
  BehaviorAssignChoices,
  BehaviorAssigned,
  BehaviorAssignMember,
  BehaviorAssignPlan,
  BehaviorAssignSettings,
  BehaviorCondition,
  BehaviorEditField,
  BehaviorEditStep,
  BehaviorEditTool,
  BehaviorMassEdited,
  BehaviorMassEditPlan,
  BehaviorObjectKind,
  BehaviorObjectQuery,
  BehaviorScanTool,
  BehaviorTemplateInfo,
  BehaviorTemplateInputs,
  BehaviorTemplates,
  ScanScope,
  SearchMode,
} from '../../../bindings/ed-havok/behavior_tools'

export class ScanForm {
  scope = $state<ScanScope>('Binder')
  readonly job = new Job()

  constructor(
    readonly tool: BehaviorScanTool,
    scope: ScanScope,
  ) {
    this.scope = scope
  }
}

class SearchForm extends ScanForm {
  mode = $state<SearchMode>('Event')
  text = $state('')
  exact = $state(false)
}

class ProblemsForm extends ScanForm {
  /** The file that was checked without being asked for. It isn't checked again when that failed. */
  checked: number | undefined
}

export type ChangesFilter = 'All' | 'Events' | 'Variables' | 'Objects'

class ChangesForm {
  filter = $state<ChangesFilter>('All')
  text = $state('')
  /** The rows whose fields are listed. */
  open = $state.raw<number[]>([])
}

const inputsOf = ({ category, reference, needsReference, groups, first, count, step }: BehaviorTemplateInfo) => ({
  category: category.value,
  reference: reference.value,
  fromReference: needsReference || !groups.length,
  groups: groups.flatMap(({ isDefault }, index) => (isDefault ? [index] : [])),
  first: first.value,
  count: count.value,
  step: step.value,
  state: null,
  excluded: [],
})

class TemplatesForm {
  loaded = $state.raw<BehaviorTemplates | null>(null)
  readonly loading = new Job<BehaviorTemplates>()
  readonly applying = new Job<string>()
  index = $state(0)
  inputs = $state.raw<BehaviorTemplateInputs | null>(null)
  showRegistered = $state(false)
  showNoSelector = $state(true)
  /** What came of the last one that was applied. */
  result = $state<string | null>(null)

  get template(): BehaviorTemplateInfo | undefined {
    return this.loaded?.templates[this.index]
  }

  /** The files can have changed: the same template stays chosen when it is still there. */
  load(loaded: BehaviorTemplates) {
    const name = this.template?.name
    this.loaded = loaded
    this.pick(
      Math.max(
        loaded.templates.findIndex((template) => template.name === name),
        0,
      ),
    )
  }

  pick(index: number) {
    this.index = index
    this.inputs = this.template ? inputsOf(this.template) : null
    this.result = null
  }

  /** What was left out was so for other animations. */
  set(inputs: Partial<BehaviorTemplateInputs>) {
    if (this.inputs) this.inputs = { ...this.inputs, excluded: [], ...inputs }
  }

  include(animation: number, isIncluded: boolean) {
    const others = this.inputs?.excluded.filter((other) => other !== animation) ?? []
    this.set({ excluded: isIncluded ? others : [...others, animation] })
  }
}

const noFilter = () => ({ search: '', exact: false })
const newCondition = (): BehaviorCondition => ({ field: '', comparison: 'Equals', value: '' })

/** A plan for what was found, and what it is about. Null when it couldn't be made. */
interface Planned<P> {
  about: string
  plan: P | null
}

/** What Variable Assignment and Mass Edit begin with. */
abstract class EditForm<P> {
  tab = $state('find')
  inBinder = $state(false)
  kind = $state<BehaviorObjectKind>('All')
  class = $state('')
  name = $state('')
  animation = $state('')
  machine = $state('')
  conditions = $state<BehaviorCondition[]>([])
  exact = $state(false)
  showMatches = $state(true)
  matchFilter = $state.raw(noFilter())
  readonly job = new Job()

  planned = $state.raw<Planned<P> | null>(null)
  showPlan = $state(true)
  planFilter = $state.raw(noFilter())

  constructor(
    readonly tool: BehaviorEditTool,
    kind: BehaviorObjectKind,
  ) {
    this.kind = kind
  }

  /** Of clips and selectors the class is known. */
  get hasClass(): boolean {
    return this.tool === 'MassEdit' || this.kind === 'AnyBindable'
  }

  get query(): BehaviorObjectQuery {
    const { inBinder, kind, name, animation, machine, exact } = this
    return {
      inBinder,
      kind,
      class: this.hasClass ? this.class : '',
      name,
      animation,
      machine,
      conditions: $state.snapshot(this.conditions).filter(({ field }) => field.trim()),
      exact,
    }
  }

  addCondition() {
    this.conditions.push(newCondition())
  }

  /** Where to look stays, and the kind. */
  clear() {
    this.class = this.name = this.animation = this.machine = ''
    this.conditions = []
  }
}

export class AssignForm extends EditForm<BehaviorAssignPlan> {
  variable = $state('')
  create = $state(true)
  ty = $state('VARIABLE_TYPE_REAL')
  real = $state(1)
  int = $state(0)
  member = $state<string | null>(null)
  replace = $state(false)
  /** What came of the last one, and which objects these were. */
  result = $state.raw<(BehaviorAssigned & { found: number }) | null>(null)

  constructor() {
    super('Assign', 'Clips')
  }

  /** What was found before stays the choice when it is there again. */
  take({ members }: BehaviorAssignChoices) {
    if (members.some(({ name }) => name === this.member)) return
    const usual = members.find(({ name }) => name === 'playbackSpeed') ?? members[0]
    this.member = null
    if (usual) this.pick(usual)
  }

  pick({ name, suggested }: BehaviorAssignMember) {
    this.member = name
    this.ty = suggested
  }

  /** Null until they are complete. */
  get settings(): BehaviorAssignSettings | null {
    const { ty, create, member, replace } = this
    const variable = this.variable.trim()
    if (!variable || member === null) return null
    return { variable, ty, initial: ty === 'VARIABLE_TYPE_REAL' ? this.real : this.int, create, member, replace }
  }
}

const newStep = (): BehaviorEditStep => ({ field: '', operator: 'Set', value: '', value2: '' })

export class MassEditForm extends EditForm<BehaviorMassEditPlan> {
  steps = $state<BehaviorEditStep[]>([newStep()])
  /** The reasons whose objects are listed. */
  openSkips = $state.raw<number[]>([])
  /** What was changed, and which objects these were. */
  applied = $state.raw<(BehaviorMassEdited & { found: number }) | null>(null)

  constructor() {
    super('MassEdit', 'All')
  }

  /** Without a field it isn't a step yet. */
  get wanted(): BehaviorEditStep[] {
    return $state.snapshot(this.steps).filter(({ field }) => field)
  }

  addStep() {
    this.steps.push(newStep())
  }

  pick(step: BehaviorEditStep, field: BehaviorEditField, before: BehaviorEditField | undefined) {
    if (step.field === field.name) return
    const operator = field.operators.includes(step.operator) ? step.operator : (field.operators[0] ?? 'Set')
    const isLike = before?.kind === field.kind && before.ty === field.ty
    Object.assign(step, { field: field.name, operator, ...(isLike ? {} : { value: '', value2: '' }) })
  }
}

class Forms {
  readonly search = new SearchForm('Search', 'Binder')
  readonly problems = new ProblemsForm('Problems', 'File')
  readonly changes = new ChangesForm()
  readonly merge = new MergeForm()
  readonly templates = new TemplatesForm()
  readonly assign = new AssignForm()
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
    if (editor === 'behavior' && change === 'Closed') all.delete(`${project}/${view}`)
  })
  onEvent('projects-changed', ({ open }) => {
    const isOpen = (key: string) => open.some(({ id }) => key.startsWith(`${id}/`))
    for (const key of [...all.keys()]) if (!isOpen(key)) all.delete(key)
  })
}

export const isSame = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b)
