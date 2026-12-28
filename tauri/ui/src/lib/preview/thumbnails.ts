import { SvelteMap } from 'svelte/reactivity'
import { ApiError, type Task } from '$lib/api'
import type { ModelPreviewEntry } from '../../bindings/sb-render/viewport_ui'

/** Match the renderer's ASCII case-insensitive cache without merging maps or model kinds. */
export const thumbnailKey = (entry: ModelPreviewEntry) =>
  JSON.stringify([entry.kind, entry.mapId, entry.id]).replace(/[A-Z]/g, (letter) => letter.toLowerCase())

/** Visible entries win, with the fifty nearest at both ends prefetched in alternating order. */
export function nearby<T>(entries: readonly T[], first: number, last: number): T[] {
  const start = Math.max(0, first)
  const end = Math.min(entries.length, last)
  if (start >= end) return []
  const result = entries.slice(start, end)
  for (let n = 0; n < 50; n++) {
    if (end + n < entries.length) result.push(entries[end + n]!)
    if (start - n - 1 >= 0) result.push(entries[start - n - 1]!)
  }
  return result
}

interface Pictures {
  create: (bytes: ArrayBuffer) => string
  revoke: (url: string) => void
}

const pictures: Pictures = {
  create: (bytes) => URL.createObjectURL(new Blob([bytes], { type: 'image/png' })),
  revoke: (url) => URL.revokeObjectURL(url),
}

/** At most one render per browser. Only the current range retains decoded images. The larger
 * project cache lives in Rust, so switching browsers never requires keeping a hidden DOM alive. */
export class Thumbnails {
  private readonly shown = new SvelteMap<string, { url: string | null; reason?: string }>()
  private wanted = new Map<string, ModelPreviewEntry>()
  private current?: { key: string; task: Task<ArrayBuffer>; cancelled: boolean }
  private paused = false
  private closed = false
  constructor(
    private readonly load: (entry: ModelPreviewEntry) => Task<ArrayBuffer>,
    private readonly onerror: (error: ApiError | undefined) => void,
    private readonly files = pictures,
  ) {}

  get(entry: ModelPreviewEntry) {
    return this.shown.get(thumbnailKey(entry))?.url
  }

  reason(entry: ModelPreviewEntry) {
    return this.shown.get(thumbnailKey(entry))?.reason
  }

  show(entries: readonly ModelPreviewEntry[]) {
    if (this.closed) return
    this.wanted = new Map(entries.map((entry) => [thumbnailKey(entry), entry]))
    for (const [key, { url }] of this.shown) {
      if (this.wanted.has(key)) continue
      if (url) this.files.revoke(url)
      this.shown.delete(key)
    }
    if (this.current && !this.wanted.has(this.current.key)) this.cancel()
    this.next()
  }

  retry() {
    if (this.closed) return
    this.paused = false
    this.onerror(undefined)
    this.next()
  }

  private cancel() {
    if (!this.current || this.current.cancelled) return
    // Even if the same entry comes back into view, its old result is stale.
    this.current.cancelled = true
    void this.current.task.cancel().catch(() => {})
  }

  private next() {
    if (this.current || this.closed || this.paused) return
    for (const [key, entry] of this.wanted) {
      if (this.shown.has(key)) continue
      const task = this.load(entry)
      const request = { key, task, cancelled: false }
      this.current = request
      void task.done
        .then((bytes) => {
          if (!request.cancelled) this.shown.set(key, { url: bytes.byteLength ? this.files.create(bytes) : null })
        })
        .catch((reason: unknown) => {
          if (request.cancelled) return
          const error = ApiError.from(reason)
          if (error.code === 'NotFound' || error.code === 'Invalid') {
            this.shown.set(key, { url: null, reason: error.message })
          } else {
            // A renderer failure affects the whole queue. A user-cancelled task must also
            // stay stopped until Retry, even if scrolling changes the requested range.
            this.paused = true
            this.onerror(error)
          }
        })
        .finally(() => {
          this.current = undefined
          this.next()
        })
      break
    }
  }

  dispose() {
    this.closed = true
    this.wanted.clear()
    this.cancel()
    for (const { url } of this.shown.values()) if (url) this.files.revoke(url)
    this.shown.clear()
  }
}
