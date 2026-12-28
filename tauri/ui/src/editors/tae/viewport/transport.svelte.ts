import { untrack } from 'svelte'
import { SvelteMap } from 'svelte/reactivity'
import { ApiError, useProject, type Event, type ProjectApi } from '$lib/api'
import { useViewport } from '$lib/viewport/panels/active.svelte'
import { rigColor } from '$lib/viewport/panels/colors'
import type {
  TaeAction as Action,
  TaeChoice as Choice,
  TaeStatus as Status,
  TaePicture,
  ViewportId,
} from '../../../bindings/ed-tae/viewport'
import { panelOutdated } from '../ui/shared.svelte'

export function invalidation(project: number, view: () => number) {
  const relevant = panelOutdated(project, view)
  return (event: Event, last: TaePicture | undefined) => {
    if (event.kind === 'settings-changed') {
      if (
        !event.keys.length ||
        event.keys.some(
          (key) =>
            (key.startsWith('GFX_') && !rigColor(key)) ||
            key.startsWith('ModelEditor_ModelLoad_') ||
            key === 'Viewport_Enable_Texturing' ||
            key === 'Viewport_Enable_Model_Masks',
        )
      )
        return 'reload' as const
      return event.keys.some(
        (key) =>
          rigColor(key) ||
          key === 'NodeMeshSize' ||
          key === 'DummyMeshSize' ||
          key.startsWith('TimeActEditor_') ||
          key.startsWith('Viewport_') ||
          key.startsWith('ProjectileEditor_') ||
          key.startsWith('FxEditor_Viewport_'),
      )
    }
    if (event.kind === 'files-changed' && event.project === project) return 'reload' as const
    if (event.kind === 'doc-changed' && event.project === project) return true
    return relevant(event, last)
  }
}

interface Command {
  animation: number | null
  action: Action
}

/** A copy or paste immediately following a keyboard seek reads the new
 * cursor even when the presenter is compiling a shader. */
function predict(status: Status, action: Action): Status {
  let time = status.time
  switch (action.kind) {
    case 'Play':
      return {
        ...status,
        playing: action.playing && status.duration > 0,
        pending: false,
        time: action.playing && !status.playing && time >= status.duration ? 0 : time,
      }
    case 'Loop':
      return { ...status, looping: action.enabled }
    case 'Speed':
      return { ...status, speed: action.value }
    case 'Stop':
      time = 0
      break
    case 'Seek':
      time = action.seconds
      break
    case 'Step': {
      const frame = time / status.frameDuration
      const whole = Math.floor(frame)
      const nearest = frame - whole === 0.5 && !(whole % 2) ? whole : Math.round(frame)
      time = (nearest + action.frames) * status.frameDuration
      break
    }
    default:
      return status
  }
  return { ...status, time: Math.min(Math.max(time, 0), status.duration), playing: false, pending: false }
}

/** Commands travel in order. A later scrub supersedes a queued scrub but
 * never crosses a step or play command. Old polls can't move the cursor
 * behind a seek or put an old animation back in the graph. */
export class Transport {
  picture = $state.raw<TaePicture>()
  status = $state.raw<Status>()
  error = $state.raw<ApiError>()
  private queue: Command[] = []
  private draining = false
  private generation = 0
  private disposed = false
  private timer: ReturnType<typeof setTimeout> | undefined
  private polling = false
  constructor(
    private api: ProjectApi,
    readonly viewport: ViewportId,
  ) {}

  attach(picture: TaePicture) {
    this.picture = picture
    this.generation++
    this.queue = this.queue.filter((c) => c.animation === picture.status.animation)
    if (!this.draining || this.status?.animation !== picture.status.animation) this.status = picture.status
    this.schedule(0)
  }

  dispose() {
    this.disposed = true
    this.generation++
    this.queue = []
    clearTimeout(this.timer)
  }

  private schedule(delay: number) {
    if (this.disposed) return
    clearTimeout(this.timer)
    this.timer = setTimeout(() => void this.poll(), delay)
  }

  async poll() {
    if (this.disposed || this.polling || this.draining || !this.picture) return
    this.polling = true
    const ticket = this.generation
    try {
      const result = await this.api.call('tae/viewport/status', this.viewport)
      if (ticket === this.generation && this.picture.status.animation === result.animation) {
        this.status = result
        this.error = undefined
        if (result.next !== null) {
          await this.api.call('tae/combo/advance', { viewport: this.viewport, ticket: result.next })
        }
      }
    } catch (reason) {
      if (ticket === this.generation) this.error = ApiError.from(reason)
    } finally {
      this.polling = false
      this.schedule(
        ticket !== this.generation
          ? 0
          : this.status?.playing || this.status?.pending || this.status?.next != null || this.status?.media.loading
            ? 30
            : 700,
      )
    }
  }

  async choose(choice: Choice) {
    await this.api.call('tae/viewport/choose', { viewport: this.viewport, choice })
  }

  send(action: Action) {
    if (!this.status || this.disposed) return
    const animation = this.status.animation
    const previous = this.queue.at(-1)
    if (
      previous?.animation === animation &&
      previous.action.kind === action.kind &&
      (action.kind === 'Seek' || action.kind === 'Speed')
    )
      this.queue.pop()
    this.queue.push({ animation, action })
    this.status = predict(this.status, action)
    this.generation++
    if (!this.draining) void this.drain()
  }

  private async drain() {
    this.draining = true
    try {
      while (this.queue.length && !this.disposed) {
        const command = this.queue.shift()!
        try {
          const result = await this.api.call('tae/viewport/control', { viewport: this.viewport, ...command })
          if (!this.disposed && result.animation === this.picture?.status.animation) {
            this.status = this.queue.reduce((state, c) => predict(state, c.action), result)
            this.error = undefined
          }
        } catch (reason) {
          if (!this.disposed && command.animation === this.picture?.status.animation) this.error = ApiError.from(reason)
        }
      }
    } finally {
      this.draining = false
      this.schedule(24)
    }
  }
}

const transports = new SvelteMap<string, Transport>()
const key = (api: ProjectApi, id: ViewportId) => JSON.stringify([api.id, id])

export function mountTransport(api: ProjectApi, id: () => ViewportId | undefined, read: () => TaePicture | undefined) {
  const active = $derived.by(() => {
    const viewport = id()
    if (viewport !== undefined) return new Transport(api, viewport)
  })
  $effect(() => {
    const transport = active
    if (!transport) return
    const name = key(api, transport.viewport)
    transports.set(name, transport)
    return () => {
      if (transports.get(name) === transport) transports.delete(name)
      transport.dispose()
    }
  })
  $effect(() => {
    const transport = active
    const picture = read()
    if (transport && picture) untrack(() => transport.attach(picture))
  })
  return {
    get active() {
      return active
    },
  }
}

export function useTransport() {
  const api = useProject()
  const viewport = useViewport()
  return {
    get active() {
      const id = viewport.id
      if (id !== undefined) return transports.get(key(api, id))
    },
  }
}
