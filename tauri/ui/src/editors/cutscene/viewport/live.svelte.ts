import { untrack } from 'svelte'
import { SvelteMap } from 'svelte/reactivity'
import type { Event, ProjectApi } from '$lib/api'
import { report } from '$lib/shell'
import { useViewport } from '$lib/viewport/panels/active.svelte'
import type { CutsceneChoice, CutsceneOverlay, CutscenePicture, Pose } from '../../../bindings/ed-cutscene/viewport'
import type { Clock } from '../ui/shared.svelte'

interface Mounted {
  id: number
  picture: CutscenePicture
  readonly overlay: CutsceneOverlay | undefined
  choose: (choice: CutsceneChoice) => Promise<unknown>
}

const live = new SvelteMap<number, Mounted>()

/** Tool panels follow the active view, even while two cuts share the same file. */
export function useScene() {
  const viewport = useViewport()
  return {
    get active() {
      return viewport.id === undefined ? undefined : live.get(viewport.id)
    },
  }
}

export function invalidation(project: number, view: () => number) {
  return (event: Event) => {
    if (event.kind === 'settings-changed') {
      if (
        !event.keys.length ||
        event.keys.some(
          (k) => k.startsWith('GFX_') || k === 'Viewport_Enable_Texturing' || k === 'Viewport_Enable_Model_Masks',
        )
      )
        return 'reload' as const
      return event.keys.some((k) =>
        ['Viewport_', 'CutsceneEditor_', 'SoundEditor_', 'FxEditor_'].some((prefix) => k.startsWith(prefix)),
      )
    }
    if (event.kind === 'files-changed' && event.project === project) return 'reload' as const
    // Captions, sound events, lighting and equipment can start depending on a previously unloaded doc.
    if (event.kind === 'doc-changed') return event.project === project
    if (event.kind === 'locale-changed') return true
    return (
      event.kind === 'view-changed' &&
      event.project === project &&
      event.editor === 'cutscene' &&
      event.view === view() &&
      event.change !== 'Closed'
    )
  }
}

/** The presenter has its own clock. A play, stop, seek or viewport change must
 * reach it immediately. While playing, send occasional clock corrections and
 * sample the captions and fades at the frame the presenter actually drew. */
export class Frames {
  private closed = false
  private sleeping = false
  private pending?: Pose
  private sending = false
  private last?: Pose
  private issued = 0
  private timer?: ReturnType<typeof setTimeout>
  constructor(
    private send: (args: Pose) => Promise<unknown>,
    private read: () => Promise<CutsceneOverlay>,
    private update: (overlay: CutsceneOverlay) => void,
    private failed: (reason: unknown) => void,
  ) {}
  close() {
    this.closed = true
    this.pending = undefined
    clearTimeout(this.timer)
  }
  push(pose: Pose, now = performance.now(), visible = true) {
    if (this.closed || (!visible && this.sleeping)) return
    this.sleeping = !visible
    // A hidden dock stops requesting pictures, so native playback cannot
    // rely on another drawing callback to release voices or pending cues.
    if (!visible) pose = { ...pose, playing: false }
    const last = this.last
    if (
      last?.playing &&
      pose.playing &&
      pose.scale === last.scale &&
      pose.frame >= last.frame &&
      pose.frame - last.frame < 15 &&
      now - this.issued < 200
    )
      return
    this.last = pose
    this.issued = now
    this.pending = pose
    clearTimeout(this.timer)
    if (!this.sending) void this.flush()
  }
  private async flush() {
    this.sending = true
    try {
      while (this.pending) {
        const pose = this.pending
        this.pending = undefined
        await this.send(pose)
      }
      if (!this.closed && !this.sleeping) this.timer = setTimeout(() => void this.sample(this.last!, 0), 16)
    } catch (error) {
      if (!this.closed) this.failed(error)
    } finally {
      this.sending = false
      if (this.pending) void this.flush()
    }
  }
  private async sample(pose: Pose, attempt: number) {
    if (this.closed || this.last !== pose) return
    try {
      const overlay = await this.read()
      if (this.closed || this.last !== pose || pose.ticket !== overlay.ticket) return
      this.update(overlay)
      if (pose.playing || (attempt < 6 && Math.abs(pose.frame - overlay.frame) > 0.01)) {
        this.timer = setTimeout(() => void this.sample(pose, attempt + 1), 33)
      }
    } catch (error) {
      if (!this.closed && this.last === pose) this.failed(error)
    }
  }
}

export function connect(
  api: ProjectApi,
  clock: () => Clock,
  scene: { id: number | undefined; picture: CutscenePicture | undefined },
  visible: () => boolean = () => true,
) {
  let frames = $state.raw<Frames>()
  let overlay = $state.raw<CutsceneOverlay>()
  $effect(() => {
    const id = scene.id,
      picture = scene.picture
    if (id === undefined || !picture) return
    const { ticket } = picture
    overlay = undefined
    const queue = new Frames(
      (args) => api.call('cutscene/viewport/pose', args),
      () => api.call('cutscene/viewport/overlay', id),
      (next) => (overlay = next),
      report,
    )
    frames = queue
    live.set(id, {
      id,
      picture,
      get overlay() {
        return overlay
      },
      choose: (choice) => api.call('cutscene/viewport/choose', { viewport: id, ticket, choice }),
    })
    return () => {
      queue.close()
      frames = undefined
      live.delete(id)
    }
  })
  $effect(() => {
    const viewport = scene.id,
      picture = scene.picture,
      now = clock()
    if (!frames || viewport === undefined || picture?.cut == null) return
    const awake = visible() && picture.doc === now.doc && picture.cut === now.cut
    const pose = {
      viewport,
      ticket: picture.ticket,
      cut: picture.cut,
      frame: awake ? now.at : untrack(() => now.at),
      playing: awake && now.playing,
      scale: window.devicePixelRatio,
    }
    untrack(() => frames?.push(pose, undefined, awake))
  })
  return {
    get active() {
      return scene.id === undefined ? undefined : live.get(scene.id)
    },
  }
}
