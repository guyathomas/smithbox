/** The clock of the selected clip. Times are frames, which may have a fraction while it plays. */
export class Clock {
  at = $state(0)
  playing = $state(false)
  loop = $state(true)
  speed = $state(1)
  last = $state(0)
  /** Frames a second. */
  rate = $state(30)
  private clip?: number

  /** The one that is seen. */
  get frame() {
    // A sum of steps can end a little before a whole one
    return Math.min(Math.floor(this.at + 1e-4), this.last)
  }

  /** Another clip begins at its start, and the same one stays where it is. */
  show(clip: number, frames: number, seconds: number) {
    this.last = Math.max(frames - 1, 0)
    this.rate = seconds > 0 ? 1 / seconds : 30
    if (clip !== this.clip) [this.at, this.playing] = [0, false]
    this.clip = clip
    this.at = Math.min(this.at, this.last)
  }

  /** It stops at that frame. */
  readonly seek = (at: number) => {
    this.playing = false
    this.at = Math.min(Math.max(Math.round(at), 0), this.last)
  }

  readonly step = (by: number) => this.seek(this.frame + by)

  readonly toggle = () => {
    // One that has ended begins again
    if (!this.playing && this.at >= this.last) this.at = 0
    this.playing = !this.playing && this.last > 0
  }

  /** So many seconds went by. */
  run(seconds: number) {
    const at = this.at + seconds * this.rate * this.speed
    if (at <= this.last) this.at = at
    else if (this.loop && this.last > 0) this.at = at % this.last
    else [this.at, this.playing] = [this.last, false]
  }
}

/** Runs the clock while a panel shows it. */
export function useClock(clock: Clock) {
  $effect(() => {
    if (!clock.playing) return
    let last = performance.now()
    let request = requestAnimationFrame(run)
    function run(now: number) {
      clock.run(Math.max(now - last, 0) / 1000)
      last = now
      request = requestAnimationFrame(run)
    }
    return () => cancelAnimationFrame(request)
  })
}
