/** The clock of the graph, in frames. The viewport gets one of its own in Rust with script-tae-playback, which this follows then. */
const FPS = 30

/** `length`: how many frames are played. */
export function usePlayer(length: () => number) {
  let at = $state(0)
  let playing = $state(false)
  let loop = $state(true)
  let speed = $state(1)

  $effect(() => {
    if (!playing) return
    let last = performance.now()
    let request = requestAnimationFrame(run)
    function run(now: number) {
      const next = at + ((now - last) / 1000) * FPS * speed
      last = now
      const end = length()
      if (next < end) at = next
      else if (loop && end > 0) at = next % end
      else [at, playing] = [end, false]
      if (playing) request = requestAnimationFrame(run)
    }
    return () => cancelAnimationFrame(request)
  })

  /** Pauses, as in the C# program. */
  const seek = (to: number) => {
    playing = false
    at = Math.min(Math.max(to, 0), length())
  }
  return {
    get at() {
      return at
    },
    get playing() {
      return playing
    },
    get loop() {
      return loop
    },
    set loop(on) {
      loop = on
    },
    get speed() {
      return speed
    },
    set speed(to) {
      speed = to
    },
    seek,
    step: (by: number) => seek(Math.round(at) + by),
    start: () => seek(0),
    end: () => seek(length()),
    toggle() {
      if (!playing && at >= length()) at = 0
      playing = !playing
    },
  }
}
export type Player = ReturnType<typeof usePlayer>
