import { onEvent, resource, useProject, type Event, type HistoryId, type ProjectId } from '$lib/api'
import { t, type Outdated } from '$lib/kit'
import { Job, navigate, report } from '$lib/shell'
import type {
  FaceFileInfo,
  FaceImportOptions,
  FaceLibrary,
  FaceLibraryFiles,
  FaceRandomiseOptions,
} from '../../../bindings/ed-facegen/facegen_core'
import type { FacePanel, FaceUsageFilter } from '../../../bindings/ed-facegen/ui'

export const run = (done: Promise<unknown>) => void done.catch(report)

/** Every edit of a face is a step of the Param Editor. */
export const history: HistoryId = { editor: 'param', view: 0 }

const newSeed = () => Math.floor(Math.random() * 0x10000)

/** What the tools and the list of a project keep while they aren't shown. */
export class FaceState {
  usage = $state<FaceUsageFilter>('All')
  /** The groups of fields that are closed. */
  closed = $state<string[]>([])

  readonly random = $state<FaceRandomiseOptions>({
    strength: 0.5,
    aroundCurrent: true,
    parts: true,
    colors: true,
    lockedGroups: [],
  })
  /** That of the next use, so that a result can be made again. */
  seed = $state(newSeed())
  variations = $state(5)

  /** Whether the faces were checked. The answer follows what is edited then. */
  checked = $state(false)

  saveTo = $state<FaceLibrary>('Shared')
  library = $state<FaceLibrary>('Shared')
  readonly libraries = $state<Partial<Record<FaceLibrary, FaceLibraryFiles>>>({})
  search = $state('')
  /** The file to import. */
  picked = $state.raw<FaceFileInfo>()
  readonly take = $state<FaceImportOptions>({ shape: true, colors: true, parts: true, other: false })
  /** What the last import did. */
  notes = $state.raw<string[]>([])
  readonly reading = new Job<FaceLibraryFiles>()

  drawSeed() {
    this.seed = newSeed()
  }
}

const states = new Map<ProjectId, FaceState>()
let isWatched = false

export function stateOf(project: ProjectId): FaceState {
  if (!isWatched) {
    isWatched = true
    onEvent('projects-changed', ({ open }) => {
      for (const id of [...states.keys()]) if (!open.some((project) => project.id === id)) states.delete(id)
    })
  }
  const known = states.get(project) ?? new FaceState()
  states.set(project, known)
  return known
}

/** Something else is shown, or the params were read again. */
const isShown = (event: Event, project: number) =>
  event.kind === 'view-changed' &&
  event.project === project &&
  (event.editor === 'facegen' || event.editor === 'param') &&
  event.change !== 'History'

/** For answers about the faces. */
export const outdatedFor =
  (project: number) =>
  (event: Event, value: { docs: number[] } | undefined): boolean =>
    isShown(event, project) ||
    event.kind === 'locale-changed' ||
    (event.kind === 'doc-changed' &&
      event.project === project &&
      (!value || event.docs.some((doc) => value.docs.includes(doc))))

/** For the list of the faces. */
export const listOutdated =
  (project: number) =>
  (event: Event, docs: number[]): Outdated | undefined => {
    if (isShown(event, project)) return event.kind === 'view-changed' && event.editor === 'param' ? 'list' : 'rows'
    if (event.kind !== 'doc-changed' || event.project !== project) return undefined
    if (!event.docs.some((doc) => docs.includes(doc))) return undefined
    return event.cause.kind === 'Live' ? 'rows' : 'list'
  }

/** What each panel and tool needs. Call it while the component is made. */
export function useFaces() {
  const api = useProject()
  const state = stateOf(api.id)
  const answer = resource(() => api.call('facegen/panel'), { outdated: outdatedFor(api.id) })
  return {
    api,
    state,
    answer,
    get panel(): FacePanel | undefined {
      return answer.value
    },
    openInParams: (param: string, id: number) => run(navigate(`param/select/-1/${param}/${id}`, api.id)),
    /** The selected faces get random values, with the options of the tool. */
    async randomise() {
      const rows = answer.value?.selected ?? []
      if (!rows.length) return
      await api.call('facegen/randomise', {
        rows,
        sex: null,
        options: $state.snapshot(state.random),
        seed: state.seed,
      })
      state.drawSeed()
    },
  }
}

export const randomiseText = (count: number) =>
  count > 1 ? t('FACEGEN_Randomise_Selected', count) : t('FACEGEN_Randomise_Face')
