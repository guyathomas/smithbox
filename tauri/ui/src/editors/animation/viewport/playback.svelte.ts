import { untrack } from 'svelte'
import type { Event, ProjectApi } from '$lib/api'
import { report } from '$lib/shell'
import type { AnimationChoice, AnimationPicture, Pose } from '../../../bindings/ed-animation/viewport'
import { useClock } from '../ui/player.svelte'
import { run, type Shared } from '../ui/shared.svelte'

/** File and appearance changes can arrive before the first draw finishes. */
export function invalidation(project: number) {
  return (event: Event) => {
    if (event.kind === 'settings-changed') {
      if (
        !event.keys.length ||
        event.keys.some(
          (key) =>
            key.startsWith('GFX_') || key === 'Viewport_Enable_Texturing' || key === 'Viewport_Enable_Model_Masks',
        )
      )
        return 'reload' as const
      return event.keys.some((key) => key.startsWith('Interface_AnimationEditor_') || key.startsWith('Viewport_'))
    }
    if (event.kind === 'files-changed' && event.project === project) return 'reload' as const
    if (event.kind === 'doc-changed') return event.project === project
    return event.kind === 'view-changed' && event.project === project && event.editor === 'animation' && event.view <= 1
  }
}

/** Coalesce ticks when drawing takes longer than a display frame. The native
 * side checks the ticket again when applying it, including across a drag. */
export class Poses {
  private active = false
  private closed = false
  private pending?: Pose

  constructor(
    private send: (args: Pose) => Promise<unknown>,
    private failed: (error: unknown) => void,
  ) {}

  push(args: Pose) {
    if (this.closed) return
    this.pending = args
    if (!this.active) void this.draw()
  }
  close() {
    this.closed = true
    this.pending = undefined
  }
  private async draw() {
    this.active = true
    try {
      while (this.pending) {
        const next = this.pending
        this.pending = undefined
        try {
          await this.send(next)
        } catch (reason) {
          if (!this.closed) this.failed(reason)
        }
      }
    } finally {
      this.active = false
    }
  }
}

export function playback(
  api: ProjectApi,
  shared: Shared,
  scene: { id: number | undefined; picture: AnimationPicture | undefined },
) {
  const {
    clock,
    bones,
    tools: { transition },
  } = shared
  useClock(clock)
  const choose = (viewport: number, choice: AnimationChoice) =>
    run(api.call('animation/viewport/choose', { viewport, choice }))
  let poses = $state.raw<Poses>()
  $effect(() => {
    const id = scene.id
    if (id === undefined) return
    const mounted = {
      id,
      get picture() {
        return scene.picture
      },
    }
    shared.viewport = mounted
    const queue = new Poses((args) => api.call('animation/viewport/pose', args), report)
    poses = queue
    return () => {
      queue.close()
      if (shared.viewport === mounted) shared.viewport = undefined
    }
  })
  $effect(() => {
    const id = scene.id
    if (id !== undefined) choose(id, { kind: 'Ik', reach: bones.reach, keepEnd: bones.keepEnd })
  })

  const clip = $derived(scene.picture?.clip ?? null)
  const before = $derived(transition.isOn ? transition.before?.id : undefined)
  $effect(() => {
    const id = scene.id
    if (id === undefined) return
    const preview =
      before !== undefined && clip !== null
        ? { clip, before, frames: transition.frames, blend: transition.blend }
        : null
    choose(id, { kind: 'Transition', preview })
  })

  let previous: number | null = null
  let model: string | null = null
  $effect(() => {
    const answer = scene.picture
    if (!answer) return
    const { model: next, clip, frames, frameDuration, rigged, lead, blend, hold } = answer
    untrack(() => {
      if (clip !== null && frames) {
        clock.show(clip, frames - lead, frameDuration)
        if (lead) clock.begin({ lead, blend, frames })
        else clock.begin(undefined)
        if (hold !== null) clock.seek(hold)
        else if (rigged && (previous !== clip || model !== next)) clock.playing = frames > 1
      }
      previous = clip
      model = next
    })
  })
  $effect(() => {
    const viewport = scene.id
    const picture = scene.picture
    if (viewport === undefined || !picture || !picture.frames || picture.clip === null) return
    poses?.push({ viewport, clip: picture.clip, ticket: picture.ticket, at: clock.at, scale: window.devicePixelRatio })
  })
}
