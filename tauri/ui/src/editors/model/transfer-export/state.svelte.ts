import { onEvent, type ProjectId } from '$lib/api'
import { t } from '$lib/kit'
import { Job } from '$lib/shell'
import type {
  FindUsedBy,
  ModelCopyOptions,
  ModelDummyOperation,
  ModelDummyTargets,
} from '../../../bindings/ed-model/transfer_export'

/** The places that are ticked in one source. Those of another one mean other objects. */
export class Ticks {
  #source = $state.raw(0)
  #places = $state.raw<ReadonlySet<number>>(new Set())

  of(source: number): ReadonlySet<number> {
    return this.#source === source ? this.#places : new Set()
  }
  set(source: number, places: Iterable<number>) {
    this.#source = source
    this.#places = new Set(places)
  }
  toggle(source: number, place: number, on: boolean) {
    const others = [...this.of(source)].filter((other) => other !== place)
    this.set(source, on ? [...others, place] : others)
  }
}

const inOrder = (places: ReadonlySet<number>) => [...places].sort((a, b) => a - b)
export { inOrder }

/** What the user typed as a number of 32 bits. */
export function wholeNumber(text: string): number | undefined {
  if (!/^\s*[+-]?\d+\s*$/.test(text)) return undefined
  const number = Number(text)
  return Math.abs(number + 0.5) < 2 ** 31 ? number : undefined
}
export const wrongNumber = (text: string) =>
  wholeNumber(text) === undefined ? t('PROPS_Invalid_Integer', text, -(2 ** 31), 2 ** 31 - 1) : undefined

/** What a copy has said, and about which data. */
export interface Copied {
  from: number
  text: string
  skipped: readonly string[]
}

export type TransferTab = 'model' | 'export' | 'import' | 'obj'

export class TransferForm {
  tab = $state<TransferTab>('model')

  search = $state('')
  readonly picking = new Job()
  readonly dummies = new Ticks()
  readonly materials = new Ticks()
  filter = $state('')

  missingBone = $state<ModelCopyOptions['missingBone']>('Skip')
  offset = $state('0')
  materialMode = $state<ModelCopyOptions['materials']>('AddRenamed')
  copyGx = $state(true)
  copied = $state.raw<Copied>()

  selectedOnly = $state(true)
  withDummies = $state(true)
  withMaterials = $state(true)
  exported = $state.raw('')
  readonly exporting = new Job<string>()

  readonly loading = new Job()

  isListOpen = $state(false)
  objSearch = $state('')
  readonly without = new Ticks()
  readonly objPicking = new Job()
  readonly objExporting = new Job<string>()
  objExported = $state.raw('')

  get options(): ModelCopyOptions {
    const { missingBone, offset, materialMode, copyGx } = this
    return { missingBone, idOffset: wholeNumber(offset) ?? 0, materials: materialMode, copyGx }
  }
}

export class DummyForm {
  select = $state('')
  scope = $state<ModelDummyTargets['kind']>('Selected')
  ids = $state('')
  operation = $state<ModelDummyOperation>('Offset')
  value = $state('100')

  get targets(): ModelDummyTargets {
    return this.scope === 'Selected' ? { kind: 'Selected' } : { kind: 'WithIds', ids: this.ids }
  }
}

export class UsedByForm {
  model = $state('')
  ofProject = $state(true)
  loose = $state(false)
  /** What was searched for last. */
  asked = $state.raw<FindUsedBy>()
  /** The rows of the maps that are open. */
  open = $state.raw<readonly number[]>([])
  readonly job = new Job()
}

/** What the user wrote and chose for one view. It is there as long as the view is, also while no tool shows it. */
class Forms {
  readonly transfer = new TransferForm()
  readonly dummies = new DummyForm()
  readonly usedBy = new UsedByForm()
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

/** The first six, and how many more there are. */
export const someOf = (texts: readonly string[]) =>
  texts.slice(0, 6).join(', ') + (texts.length > 6 ? ` (+${texts.length - 6})` : '')
