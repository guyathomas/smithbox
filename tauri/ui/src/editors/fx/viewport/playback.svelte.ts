import { SvelteMap } from 'svelte/reactivity'
import { ApiError, useProject, type ProjectApi } from '$lib/api'
import { useViewport } from '$lib/viewport/panels/active.svelte'
import type { FxControl, FxPicture, FxStatus, ViewportId } from '../../../bindings/ed-fx/viewport'

const key = (api: ProjectApi, viewport: ViewportId) => JSON.stringify([api.id, viewport])
const players = new SvelteMap<string, Playback>()

/** Shared by the active viewport, its tree's Frame action and the Preview tool. */
export class Playback {
  picture = $state.raw<FxPicture>()
  status = $state.raw<FxStatus>()
  error = $state.raw<ApiError>()
  private version = 0
  private seeking = false
  private next: number | undefined

  constructor(
    private readonly api: ProjectApi,
    readonly viewport: ViewportId,
  ) {}

  async refresh() {
    const version = ++this.version
    try {
      const status = await this.api.call('fx/viewport/status', this.viewport)
      if (version === this.version) this.status = status
    } catch (error) {
      if (version === this.version) this.error = ApiError.from(error)
    }
  }

  async send(action: FxControl) {
    this.error = undefined
    if (action.kind !== 'seek') this.next = undefined
    try {
      await this.api.call('fx/viewport/control', { viewport: this.viewport, action })
      await this.refresh()
    } catch (error) {
      this.error = ApiError.from(error)
    }
  }

  /** Only the latest pointer position matters during a long scrub. */
  async seek(time: number) {
    this.next = time
    if (this.seeking) return
    this.seeking = true
    try {
      while (this.next !== undefined) {
        const next = this.next
        this.next = undefined
        await this.send({ kind: 'seek', time: next })
      }
    } finally {
      this.seeking = false
    }
  }
}

export function usePlayback() {
  const api = useProject()
  const view = useViewport()
  return {
    get active() {
      const id = view.id
      if (id !== undefined) return players.get(key(api, id))
    },
  }
}

export function mountPlayback(api: ProjectApi, id: () => ViewportId | undefined, read: () => FxPicture | undefined) {
  const player = $derived.by(() => {
    const current = id()
    if (current !== undefined) return new Playback(api, current)
  })
  $effect(() => {
    const p = player
    if (!p) return
    const name = key(api, p.viewport)
    players.set(name, p)
    return () => {
      if (players.get(name) === p) players.delete(name)
    }
  })
  $effect(() => {
    if (!player) return
    player.picture = read()
    void player.refresh()
  })
  $effect(() => {
    const p = player
    if (!p?.picture?.doc) return
    let disposed = false
    let timer: number
    const update = async () => {
      if (!document.hidden) await p.refresh()
      if (!disposed) timer = window.setTimeout(update, p.status?.playing ? 100 : 400)
    }
    timer = window.setTimeout(update, 100)
    return () => {
      disposed = true
      window.clearTimeout(timer)
    }
  })
  return {
    get active() {
      return player
    },
  }
}
