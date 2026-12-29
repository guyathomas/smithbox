import type { Transport } from '../viewport/transport.svelte'

/** A graph can also run when its viewport is closed or no GPU is available. */
const FPS = 30

/** `length`: how many frames are played. */
export function usePlayer(length: () => number, current: () => Transport | undefined = () => undefined) {
  let at = $state(0)
  let playing = $state(false)
  let loop = $state(true)
  let speed = $state(1)
  const transport = $derived(current())
  const status = $derived(transport?.status)

  $effect(() => {
    if (!playing || transport) return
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
    if (transport && status) {
      transport.send({ kind: 'Seek', seconds: to * status.frameDuration })
      return
    }
    playing = false
    at = Math.min(Math.max(to, 0), length())
  }
  return {
    get at() {
      return status ? status.time / status.frameDuration : at
    },
    get playing() {
      return status?.playing ?? playing
    },
    get loop() {
      return status?.looping ?? loop
    },
    set loop(on) {
      if (transport) transport.send({ kind: 'Loop', enabled: on })
      else loop = on
    },
    get speed() {
      return status?.speed ?? speed
    },
    set speed(to) {
      if (transport) transport.send({ kind: 'Speed', value: to })
      else speed = to
    },
    seek,
    step: (by: number) => (transport ? transport.send({ kind: 'Step', frames: by }) : seek(Math.round(at) + by)),
    start: () => (transport ? transport.send({ kind: 'Stop' }) : seek(0)),
    end: () => (transport && status ? transport.send({ kind: 'Seek', seconds: status.duration }) : seek(length())),
    reset() {
      playing = false
      at = 0
    },
    toggle() {
      if (transport && status) {
        transport.send({ kind: 'Play', playing: !status.playing })
        return
      }
      if (!playing && at >= length()) at = 0
      playing = !playing
    },
  }
}
export type Player = ReturnType<typeof usePlayer>
