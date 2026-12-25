/** What the user chose in the tools. It is there as long as the project is open, also while no tool shows it. */
import { onEvent, resource, type ProjectId } from '$lib/api'
import { Job } from '$lib/shell'
import type { BhvRefKind, BhvReport, BhvScope, BhvSearchFor, BhvTool } from '../../../bindings/ed-havok/bhv_ui'
import type { Bhv } from '../ui/shared.svelte'

class Tools {
  readonly search = new Tool('Search', 'Binder')
  readonly usedBy = new Tool('UsedBy', 'All')
  readonly problems = new Tool('Problems', 'Binder')
  searchFor = $state<BhvSearchFor>('Field')
  /** The key of the field to search for. Null for the first. */
  field = $state<string | null>(null)
  /** By what is searched for. */
  texts = $state<Record<BhvSearchFor, string>>({
    Field: '0',
    ConditionType: '0',
    StateId: '0',
    StateKind: '0',
    Bytes: '',
  })
  reference = $state<BhvRefKind>('TaeAnimation')
  id = $state(0)
  withTae = $state(true)
  showNotes = $state(false)
}

export class Tool {
  scope = $state<BhvScope>('Binder')
  readonly job = new Job<BhvReport>()

  constructor(
    readonly id: BhvTool,
    scope: BhvScope,
  ) {
    this.scope = scope
  }
}

const all = new Map<ProjectId, Tools>()
let isWatched = false

export function toolsOf(project: ProjectId): Tools {
  if (!isWatched) {
    isWatched = true
    onEvent('projects-changed', ({ open }) => {
      for (const id of [...all.keys()]) if (!open.some((project) => project.id === id)) all.delete(id)
    })
  }
  const known = all.get(project) ?? new Tools()
  all.set(project, known)
  return known
}

/** What the last run had to say. Call it while the component is made. */
export const reportOf = ({ api }: Bhv, { id, job }: Tool) =>
  resource(() => {
    void job.round
    return api.call('bhv/report', id)
  })
