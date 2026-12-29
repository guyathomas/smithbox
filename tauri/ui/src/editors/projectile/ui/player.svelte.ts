import { SvelteMap } from 'svelte/reactivity'
import { ApiError, useProject, type ProjectApi } from '$lib/api'
import { useViewport } from '$lib/viewport/panels/active.svelte'
import type { ViewportId } from '../../../bindings/sb-render/presenter'
import type { ProjectilePicture, ProjectileStatus } from '../../../bindings/ed-projectile/viewport'
import type { PlaybackControl } from '../../../bindings/ed-projectile/projectile_sim'

/** The Rust simulator owns the playhead. The canvas and tool share a single poll,
 * so closing the tool cannot stop playback and two panels cannot double-step. */
class Player {
  picture = $state.raw<ProjectilePicture>()
  status = $state.raw<ProjectileStatus>()
  error = $state.raw<ApiError>()
  private request = 0
  private seeking = false
  private next?: number
  constructor(
    private api: ProjectApi,
    readonly viewport: ViewportId,
  ) {}
  async refresh() {
    const request = ++this.request
    try {
      const latest = await this.api.call('projectile/viewport/status', this.viewport)
      if (request === this.request && latest.simulation === this.picture?.simulation) {
        this.status = latest
        this.error = undefined
      }
    } catch (e) {
      if (request === this.request) this.error = ApiError.from(e)
    }
  }
  async seek(time: number) {
    this.next = time
    if (this.seeking) return
    this.seeking = true
    try {
      while (this.next !== undefined) {
        const next = this.next
        this.next = undefined
        await this.api.call('projectile/play', { kind: 'Seek', time: next })
      }
    } finally {
      this.seeking = false
    }
  }
  async control(action: PlaybackControl) {
    if (action.kind === 'Seek') return this.seek(action.time)
    this.next = undefined
    await this.api.call('projectile/play', action)
  }
  frame() {
    return this.api.call('projectile/viewport/frame', this.viewport)
  }
}
const players = new SvelteMap<string, Player>()
const key = (api: ProjectApi, id: ViewportId) => JSON.stringify([api.id, id])

export function usePlayer() {
  const api = useProject()
  const view = useViewport()
  return {
    get active() {
      const id = view.id
      if (id !== undefined) return players.get(key(api, id))
    },
  }
}

export function mount(
  api: ProjectApi,
  read: () => ViewportId | undefined,
  picture: () => ProjectilePicture | undefined,
) {
  const active = $derived.by(() => {
    const viewport = read()
    return viewport === undefined ? undefined : new Player(api, viewport)
  })
  $effect(() => {
    const player = active
    if (!player) return
    const id = key(api, player.viewport)
    players.set(id, player)
    return () => {
      if (players.get(id) === player) players.delete(id)
    }
  })
  $effect(() => {
    const player = active
    if (!player) return
    player.picture = picture()
    if (!player.picture) return
    let disposed = false
    let timer: number | undefined
    async function update(current: Player) {
      if (!document.hidden) await current.refresh()
      if (!disposed) timer = window.setTimeout(() => void update(current), current.status?.playing ? 50 : 240)
    }
    void update(player)
    return () => {
      disposed = true
      window.clearTimeout(timer)
    }
  })
  return {
    get active() {
      return active
    },
  }
}
