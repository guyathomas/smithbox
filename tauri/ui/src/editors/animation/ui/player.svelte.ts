/** What plays while the way into the clip is shown: the end of another one before it. */
export interface Preview {
  /** The frame at which the clip starts. */
  lead: number
  /** Over how many frames the two go over into each other. */
  blend: number
  /** Of both together. */
  frames: number
}

/** The clock of the selected clip. Times are frames, which may have a fraction while it plays. */
export class Clock {
  /** In what plays, which begins with the preview if there is one. */
  at = $state(0)
  preview = $state.raw<Preview>()
  playing = $state(false)
  loop = $state(true)
  speed = $state(1)
  /** Of the clip. */
  last = $state(0)
  /** Frames a second. */
  rate = $state(30)
  private clip?: number

  /** The last frame of what plays. */
  get end() {
    return this.preview ? this.preview.frames - 1 : this.last
  }

  /** The one that is seen, of what plays. */
  get played() {
    // A sum of steps can end a little before a whole one
    return Math.min(Math.floor(this.at + 1e-4), this.end)
  }

  /** The same of the clip, its first one before it starts. */
  get frame() {
    return Math.min(Math.max(this.played - this.lead, 0), this.last)
  }

  private get lead() {
    return this.preview?.lead ?? 0
  }

  /** Begins with it, or goes on in the clip alone. */
  begin(preview: Preview | undefined) {
    const before = this.preview
    if (before?.lead === preview?.lead && before?.blend === preview?.blend && before?.frames === preview?.frames) return
    const { lead } = this
    this.preview = preview
    if (preview && !lead) [this.at, this.playing] = [0, true]
    else this.at = Math.min(Math.max(this.at - lead + this.lead, 0), this.end)
  }

  /** Another clip begins at its start, and the same one stays where it is. */
  show(clip: number, frames: number, seconds: number) {
    this.last = Math.max(frames - 1, 0)
    this.rate = seconds > 0 ? 1 / seconds : 30
    if (clip !== this.clip) [this.at, this.playing] = [0, false]
    this.clip = clip
    this.at = Math.min(this.at, this.end)
  }

  /** It stops at that frame of the clip. */
  readonly seek = (at: number) => this.seekPlayed(Math.max(Math.round(at), 0) + this.lead)

  readonly seekPlayed = (at: number) => {
    this.playing = false
    this.at = Math.min(Math.max(Math.round(at), 0), this.end)
  }

  readonly step = (by: number) => this.seekPlayed(this.played + by)

  readonly toggle = () => {
    // One that has ended begins again
    if (!this.playing && this.at >= this.end) this.at = 0
    this.playing = !this.playing && this.end > 0
  }

  /** So many seconds went by. */
  run(seconds: number) {
    const at = this.at + seconds * this.rate * this.speed
    if (at <= this.end) this.at = at
    else if (this.loop && this.end > 0) this.at = at % this.end
    else [this.at, this.playing] = [this.end, false]
  }
}

/** The viewport and timeline may be visible independently or together. */
const drivers = new WeakMap<Clock, { refs: number; request: number }>()
export function drive(clock: Clock) {
  let existing = drivers.get(clock)
  if (!existing) {
    let last = performance.now()
    const driver = { refs: 0, request: requestAnimationFrame(run) }
    function run(now: number) {
      clock.run(Math.max(now - last, 0) / 1000)
      last = now
      driver.request = requestAnimationFrame(run)
    }
    existing = driver
    drivers.set(clock, existing)
  }
  const shared = existing
  shared.refs++
  return () => {
    if (--shared.refs === 0) {
      cancelAnimationFrame(shared.request)
      drivers.delete(clock)
    }
  }
}
export function useClock(clock: Clock) {
  $effect(() => {
    if (clock.playing) return drive(clock)
  })
}
