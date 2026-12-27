import { SvelteMap, SvelteSet } from 'svelte/reactivity'
import { ApiError, type Task, type TaskOptions } from '$lib/api'
import { Job } from '$lib/shell'
import type { DocId } from '../../../bindings/contract'
import type {
  AddedMapTextures,
  MapPartTransferReport,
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
}
export const partsOf = perView(() => new PartTransfer())
