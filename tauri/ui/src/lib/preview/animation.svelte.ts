import { SvelteMap } from 'svelte/reactivity'
import { ApiError, type ProjectApi, type Task } from '$lib/api'
import type { Action, AnimationStatus, Catalog, ViewportId } from '../../bindings/ed-preview/animation'

const mounted = new SvelteMap<string, Transport>()

function key(api: ProjectApi, id: ViewportId) {
  return JSON.stringify([api.id, id])
}

/** Small status messages follow a running clip. The catalog, which can be thousands of items,
 * is requested only by a visible browser and when the target, package or decode status changes. */
export class Transport {
  status = $state.raw<AnimationStatus>()
  statusError = $state.raw<ApiError>()
  private commandError = $state.raw<ApiError>()
  readonly error = $derived(this.statusError ?? this.commandError)
  catalogRevision = $state(0)
  private starts = new SvelteMap<Task<unknown>, number | undefined>()
  stopping = $state(false)
  busy = $derived([...this.starts.values()].some((target) => target !== undefined))
  batch = $derived([...this.starts.values()].includes(undefined))
  selected = $derived(this.status?.target ?? undefined)
  current = $derived(this.status?.active.find((item) => item.target === this.selected))
  active = $derived(this.status?.active.length ?? 0)
  moving = $derived(this.status?.active.some((item) => item.playing) ?? false)
  private latest = 0

  constructor(
    private api: ProjectApi,
    readonly viewport: ViewportId,
  ) {}

  async refresh() {
    const id = ++this.latest
    try {
      const status = await this.api.call('preview/animation/status', this.viewport)
      if (id === this.latest) {
        this.status = status
        this.statusError = undefined
      }
    } catch (reason) {
      if (id === this.latest) this.statusError = ApiError.from(reason)
    }
  }

  catalog(target: number): Promise<Catalog | null> {
    return this.api.startTask('preview/animation/list', { viewport: this.viewport, target }).done
  }

  // A map batch and a manual clip can run concurrently. The backend lets the manual
  // choice replace one member of the batch while other characters continue loading.
  async start(task: Task<unknown>, target?: number) {
    this.starts.set(task, target)
    this.commandError = undefined
    try {
      await task.done
      // A map batch skips bad clips and returns the number it could start.
      if (target === undefined && this.starts.has(task)) this.catalogRevision++
    } catch (reason) {
      if (this.starts.has(task) && (target === undefined || target === this.selected)) {
        this.commandError = ApiError.from(reason)
        this.catalogRevision++
      }
    } finally {
      if (this.starts.delete(task)) await this.refresh()
    }
  }

  play(target: number, index: number, hold: boolean) {
    const selected = { viewport: this.viewport, target }
    return this.start(this.api.startTask('preview/animation/play', { selected, index, hold }), target)
  }

  private async command(send: () => Promise<unknown>, stopping = false, target?: number) {
    this.commandError = undefined
    try {
      if (stopping) {
        this.stopping = true
        // A queued task may not yet have registered its targets with the controller.
        // Also issue the stop edit if cancellation races with task completion.
        const cancel: Promise<void>[] = []
        for (const [task, id] of this.starts) {
          if (target !== undefined && target !== id) continue
          this.starts.delete(task)
          cancel.push(task.cancel())
        }
        await Promise.allSettled(cancel)
      }
      await send()
      if (stopping) this.catalogRevision++
    } catch (reason) {
      this.commandError = ApiError.from(reason)
    } finally {
      await this.refresh()
      if (stopping) this.stopping = false
    }
  }

  control(target: number, action: Action) {
    const selected = { viewport: this.viewport, target }
    return this.command(
      () => this.api.call('preview/animation/control', { selected, action }),
      action.kind === 'stop',
      target,
    )
  }

  stopAll() {
    return this.command(() => this.api.call('preview/animation/stop-all', this.viewport), true)
  }
}

export function transportFor(api: ProjectApi, id: ViewportId | undefined) {
  return id === undefined ? undefined : mounted.get(key(api, id))
}

export function mountTransport(api: ProjectApi, current: () => ViewportId | undefined, scene: () => unknown) {
  const transport = $derived.by(() => {
    const id = current()
    if (id !== undefined) return new Transport(api, id)
  })
  $effect(() => {
    const player = transport
    if (!player) return
    const name = key(api, player.viewport)
    mounted.set(name, player)
    return () => {
      if (mounted.get(name) === player) mounted.delete(name)
    }
  })
  $effect(() => {
    scene()
    void transport?.refresh()
  })
  $effect(() => {
    const player = transport
    if (!player?.moving) return
    let disposed = false
    let timer: ReturnType<typeof setTimeout>
    const tick = async () => {
      if (!document.hidden) await player.refresh()
      if (!disposed) timer = setTimeout(tick, 100)
    }
    timer = setTimeout(tick, 100)
    return () => {
      disposed = true
      clearTimeout(timer)
    }
  })
  return {
    get player() {
      return transport
    },
  }
}
