import { untrack } from 'svelte'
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
  statusError = $state.raw<ApiError>()
  private commandError = $state.raw<ApiError>()
  readonly error = $derived(this.statusError ?? this.commandError)
  private version = 0
  private selection = 0
  private seeking = false
  private next: number | undefined

  constructor(
    private readonly api: ProjectApi,
    readonly viewport: ViewportId,
  ) {}

  attach(picture: FxPicture | undefined) {
    if (this.picture?.doc !== picture?.doc) {
      // The viewport survives a change of effect. A scrub queued while
      // drawing its predecessor must never seek or pause the new effect.
      this.selection++
      this.version++
      this.next = undefined
      this.status = undefined
      this.statusError = undefined
      this.commandError = undefined
    }
    this.picture = picture
  }

  async refresh() {
    const version = ++this.version
    try {
      const status = await this.api.call('fx/viewport/status', this.viewport)
      if (version === this.version) {
        this.status = status
        this.statusError = undefined
      }
    } catch (error) {
      if (version === this.version) this.statusError = ApiError.from(error)
    }
  }

  async send(action: FxControl) {
    const selection = this.selection
    this.commandError = undefined
    if (action.kind !== 'seek') this.next = undefined
    try {
      await this.api.call('fx/viewport/control', { viewport: this.viewport, action })
      if (selection === this.selection) await this.refresh()
    } catch (error) {
      if (selection === this.selection) this.commandError = ApiError.from(error)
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
    const p = player
    if (!p) return
    const picture = read()
    untrack(() => p.attach(picture))
    void p.refresh()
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
