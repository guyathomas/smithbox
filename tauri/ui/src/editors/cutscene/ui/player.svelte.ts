import type { Switches } from './menus'
import { run, type Clock, type Cutscenes } from './shared.svelte'

interface Driver {
  settings: () => {
    loop: boolean
    speed: number
    through: boolean
  }
  /** A promise while the next cut loads, null to repeat this cut, undefined to stop. */
  next: () => Promise<unknown> | null | undefined
}

const playing = new WeakMap<Clock, { panels: Set<Driver>; request: number }>()

/** One frame loop per view. Detaching the timeline while a viewport remains
 * visible must not freeze its playhead or advance the next cut twice. */
export function drive(clock: Clock, panel: Driver) {
  const known = playing.get(clock)
  const active = known ?? { panels: new Set<Driver>(), request: 0 }
  active.panels.add(panel)
  if (!known) {
    playing.set(clock, active)
    let last = performance.now()
    let ended: number | null = null
    function step(now: number) {
      const [driver] = active.panels
      if (!clock.playing || !driver) return
      const { loop, speed, through } = driver.settings()
      if (ended !== null && ended === clock.cut) {
        last = now
        active.request = requestAnimationFrame(step)
        return
      }
      ended = null
      const at = clock.at + ((now - last) / 1000) * clock.framerate * speed
      last = now
      if (at <= clock.last) clock.at = at
      else if (through) {
        const shown = driver.next()
        clock.at = shown === null ? 0 : clock.last
        if (shown) {
          ended = clock.cut
          shown.catch(() => {
            if (playing.get(clock) === active && ended === clock.cut) clock.playing = false
          })
        } else if (shown === undefined) clock.playing = false
      } else if (loop) clock.at = clock.last > 0 ? at % clock.last : 0
      else [clock.at, clock.playing] = [clock.last, false]
      if (clock.playing) active.request = requestAnimationFrame(step)
    }
    active.request = requestAnimationFrame(step)
  }
  return () => {
    if (!active.panels.delete(panel) || active.panels.size) return
    cancelAnimationFrame(active.request)
    playing.delete(clock)
  }
}

export function usePlayer(cutscenes: Cutscenes, settings: Switches) {
  $effect(() => {
    const clock = cutscenes.clock
    if (!clock.playing) return
    return drive(clock, {
      settings: () => ({
        loop: settings.values.CutsceneEditor_Loop ?? true,
        speed: settings.values.CutsceneEditor_Playback_Speed ?? 1,
        through: settings.values.CutsceneEditor_Continue_To_Next_Cut ?? false,
      }),
      next: () => {
        const now = cutscenes.panel?.cut
        const next = now?.next ?? (settings.values.CutsceneEditor_Loop ? now?.first : undefined)
        if (next == null) return undefined
        if (next === now?.id) return null
        const shown = cutscenes.api.call('cutscene/view/select-cut', { ...cutscenes.ofView(), cut: next })
        run(shown)
        return shown
      },
    })
  })
}
