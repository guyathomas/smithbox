import type { Clock } from './shared.svelte'

interface Playing {
  loop: boolean
  speed: number
  /** Whether it goes on with the next cut. */
  through: boolean
}

/** Runs the clock of a view while a panel shows it. `next` shows the cut that plays after this one: null when it is the same, and
 *  undefined when there is none. */
export function usePlayer(clock: Clock, settings: () => Playing, next: () => Promise<unknown> | null | undefined) {
  $effect(() => {
    if (!clock.playing) return
    let last = performance.now()
    /** The cut that has ended, until the next one is shown. The clock begins again with it. */
    let ended: number | null = null
    let request = requestAnimationFrame(run)
    function run(now: number) {
      const { loop, speed, through } = settings()
      if (ended !== null && ended === clock.cut) {
        last = now
        request = requestAnimationFrame(run)
        return
      }
      ended = null
      const at = clock.at + ((now - last) / 1000) * clock.framerate * speed
      last = now
      if (at <= clock.last) clock.at = at
      else if (through) {
        const shown = next()
        clock.at = shown === null ? 0 : clock.last
        if (shown) {
          ended = clock.cut
          shown.catch(() => (clock.playing = false))
        } else if (shown === undefined) clock.playing = false
      } else if (loop) clock.at = clock.last > 0 ? at % clock.last : 0
      else [clock.at, clock.playing] = [clock.last, false]
      if (clock.playing) request = requestAnimationFrame(run)
    }
    return () => cancelAnimationFrame(request)
  })
}
