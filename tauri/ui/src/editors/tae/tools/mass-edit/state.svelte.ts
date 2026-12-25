import { Job } from '$lib/shell'
import type {
  Condition,
  CreateEvents,
  FindScope,
  FormField,
  MassEdit,
  MassEditFilter,
  MassEditTarget,
  Placement,
  SearchQuery,
  Step,
} from '../../../../bindings/ed-tae/tae_edit'

export type Action = 'Edit' | 'Delete' | 'Create'

const newCondition = (): Condition => ({ field: '', isPicked: false, comparison: 'Equals', value: '', value2: '' })
const newStep = (): Step => ({ field: '', operator: 'Set', value: '', inFrames: true })
const noFilter = () => ({ text: '', exact: false })
const isBlank = (text: string) => !text.trim()

/** The inputs of Mass Edit. */
export class MassEditForm {
  tab = $state<'find' | 'edit'>('find')
  scope = $state<FindScope>('CurrentTimeAct')
  target = $state<MassEditTarget>('Events')
  animation = $state('')
  eventType = $state<number | null>(null)
  /** The name or type that was typed instead of chosen. */
  event = $state('')
  conditions = $state<Condition[]>([newCondition()])
  exact = $state(false)
  showMatches = $state(true)
  matchFilter = $state.raw(noFilter())
  readonly job = new Job()
  /** Goes up with each find, since another one needs another plan. */
  finds = $state(0)
  /** The inputs of the last find. */
  found = $state('')

  action = $state<Action>('Edit')
  steps = $state<Step[]>([newStep()])
  /** What is made of animations. */
  createKind = $state<'Events' | 'Copies'>('Events')
  create = $state<Omit<CreateEvents, 'eventType'> & { eventType: number | null }>({
    eventType: null,
    placement: 'InEachAnimation',
    start: '0',
    end: '1',
    inFrames: true,
    skipExisting: true,
    steps: [newStep()],
  })
  copy = $state({ offset: '1', takeNextFree: false })
  showChanges = $state(true)
  changeFilter = $state.raw(noFilter())
  /** Works out what an edit does. */
  readonly planner = new Job()
  /** What the last plan was asked for. */
  asked = $state('')
  /** Applies and deletes. */
  readonly work = new Job()

  get inputs(): { scope: FindScope; filter: MassEditFilter } {
    const { scope, target, animation, eventType, event, exact } = this
    return {
      scope,
      filter: { target, animation, eventType, event, exact, conditions: $state.snapshot(this.conditions) },
    }
  }

  /** What to do with the matches. Null: deleting needs no plan, and an input is still missing. */
  editOf(isAboutEvents: boolean): MassEdit | null {
    if (this.action === 'Delete') return null
    if (this.action === 'Edit') {
      const steps = $state.snapshot(this.steps).filter(({ field }) => field)
      return steps.length ? { kind: 'edit', steps } : null
    }
    if (!isAboutEvents && this.createKind === 'Copies') return { kind: 'copy', ...$state.snapshot(this.copy) }
    const { eventType, steps, ...rest } = $state.snapshot(this.create)
    if (eventType === null) return null
    const placement = this.placementOf(isAboutEvents)
    return { kind: 'create', ...rest, placement, eventType, steps: steps.filter(({ field }) => field) }
  }

  /** Animations have nothing to place an event by. */
  placementOf = (isAboutEvents: boolean): Placement => (isAboutEvents ? this.create.placement : 'InEachAnimation')

  /** Events and animations have other fields. */
  setTarget(target: MassEditTarget) {
    if (target === this.target) return
    this.target = target
    this.keepFields([])
    // Animations can't be picked by their selected events
    if (target === 'Animations' && this.scope === 'SelectedEvents') this.scope = 'CurrentAnimation'
  }

  /** Lets go of the chosen fields that aren't there any more. */
  keepFields(fields: readonly FormField[]) {
    for (const condition of this.conditions)
      if (condition.isPicked && !fields.some(({ name }) => name === condition.field))
        Object.assign(condition, { field: '', isPicked: false })
  }

  setPlacement(placement: Placement) {
    if (placement === this.create.placement) return
    // Offsets begin at the times of the event, and times at the start
    Object.assign(this.create, { placement, start: '0', end: placement === 'InEachAnimation' ? '1' : '0' })
  }

  setNewType(eventType: number) {
    Object.assign(this.create, { eventType, steps: [newStep()] })
  }

  addCondition = () => void this.conditions.push(newCondition())

  /** Where to look stays, and what to do. */
  clear() {
    this.animation = this.event = ''
    this.eventType = null
    this.conditions = [newCondition()]
  }

  /** What a search was for, to find the same again (`LoadQuery`). */
  load({ scope, query }: { scope: FindScope; query: SearchQuery }) {
    const { animation, event, field, comparison, value, value2, exact } = query
    const hasCondition = ![field, value, comparison === 'Between' ? value2 : ''].every(isBlank)
    this.clear()
    Object.assign(this, { scope, animation, event, exact, tab: 'find' })
    this.target = hasCondition || !isBlank(event) ? 'Events' : 'Animations'
    if (!hasCondition) return
    // An exact search looks for the whole value
    const same = comparison === 'Contains' && exact ? 'Equals' : comparison
    this.conditions = [{ field, isPicked: false, comparison: same, value, value2 }]
  }
}

/** Another field can have other operators, and another value. */
export function pickField(step: Step, field: FormField) {
  if (step.field === field.name) return
  const operator = field.operators.includes(step.operator) ? step.operator : (field.operators[0] ?? 'Set')
  Object.assign(step, { field: field.name, operator, value: '' })
}

export const addStep = (steps: Step[]) => void steps.push(newStep())
