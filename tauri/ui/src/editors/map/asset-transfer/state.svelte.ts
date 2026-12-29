import { SvelteMap, SvelteSet } from 'svelte/reactivity'
import { ApiError, type ProjectApi, type Task, type TaskOptions } from '$lib/api'
import { confirm, t } from '$lib/kit'
import { Job } from '$lib/shell'
import type { DocId } from '../../../bindings/contract'
import type {
  AddedMapTextures,
  MapPartTransferReport,
  MapTextureReview,
  MapTextureScan,
  MapTexturesToCopy,
} from '../../../bindings/ed-maptools/asset_transfer'
import { perView } from '../ui/per-view'

/**
 * Runs a task and gives its result. Undefined when it failed, which the job shows, when it was cancelled, or when a newer one
 * took its place.
 */
export async function result<R>(job: Job<R>, start: (options: TaskOptions) => Task<R>): Promise<R | undefined> {
  let done: Promise<R | undefined> = Promise.resolve(undefined)
  const failure = await job.run((options) => {
    const task = start(options)
    done = task.done
    return task
  })
  if (failure || job.running) return undefined
  return done.catch((error) => {
    if (ApiError.from(error).code === 'Cancelled') return undefined
    throw error
  })
}

/** Saving a binder also saves pending Texture Editor changes. Bind approval to the current document revisions. */
export async function reviewTextures(
  api: ProjectApi,
  map: string,
  choice: MapTexturesToCopy | number,
): Promise<{ review?: MapTextureReview } | undefined> {
  if (typeof choice !== 'number' && choice.kind === 'None') return {}
  const review = await api.call('map/texture-transfer/review', map)
  const messages: string[] = []
  if (typeof choice === 'number') {
    messages.push(t('MAP_TextureTransfer_Confirm', choice, map, review.binders.join(', ')))
  }
  if (review.dirty.length) {
    messages.push(t('MAP_TextureTransfer_Confirm_Edits'), review.dirty.map(({ path }) => path).join('\n'))
  }
  if (
    messages.length &&
    !(await confirm({
      title: t('MAP_TextureTransfer_Confirm_Title'),
      text: messages.join('\n\n'),
      accept: t('MAP_TextureTransfer_Confirm_Add'),
    }))
  )
    return undefined
  return { review }
}

/** What a scan found, for a transfer that comes after it. */
export const toCopy = (scan: MapTextureScan): MapTexturesToCopy => ({
  kind: 'Found',
  textures: scan.missing.map(({ name, sources }) => ({ name, source: sources[0]! })),
  notFound: scan.notFound.length,
})

/** The textures that were found missing in a map, and which of them are to be copied. */
class TextureTransfer {
  scan = $state.raw<MapTextureScan>()
  /** The map that was scanned. */
  map = $state('')
  /** The names of those that aren't to be copied. */
  unchecked = new SvelteSet<string>()
  /** The binders that were chosen instead of the first. */
  sources = new SvelteMap<string, string>()
  search = $state('')
  exact = $state(false)
  added = $state.raw<AddedMapTextures>()
  scanning = new Job<MapTextureScan>()
  adding = new Job<AddedMapTextures>()

  show(map: string, scan: MapTextureScan | undefined) {
    this.map = map
    this.scan = scan
    this.unchecked.clear()
    this.sources.clear()
  }
}
export const texturesOf = perView(() => new TextureTransfer())

/** The parts of another map that are to be copied. */
class PartTransfer {
  source = $state<DocId>()
  /** Also some that are gone by now: Rust leaves them out. */
  checked = new SvelteSet<number>()
  search = $state('')
  exact = $state(false)
  report = $state.raw<MapPartTransferReport>()
  running = new Job<MapPartTransferReport>()
  tab = $state('parts')
  chooseDestination = $state(false)
}
export const partsOf = perView(() => new PartTransfer())
