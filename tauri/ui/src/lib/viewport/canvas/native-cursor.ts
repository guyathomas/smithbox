import { viewportCursor } from '$lib/api/tauri'
import { inWebview } from '$lib/api/transport'

interface Grab {
  id: number
  relative: boolean
  cursor: string
  frame?: number
  timer?: number
}

/** Desktop fallback when the browser denies Pointer Lock. A drag and a
 * first-person session share one grab, tied to this canvas. */
export class NativeCursor {
  private grab?: Grab

  constructor(
    private canvas: HTMLCanvasElement,
    private move: (by: [number, number]) => void,
  ) {}

  get active() {
    return !!this.grab
  }

  /** WebKit reports each event's movementX/Y even when the OS cursor stays put. */
  get relative() {
    return this.grab?.relative
  }

  start(ready: () => void, denied: () => void) {
    if (this.grab) return
    if (!inWebview() || !this.canvas.isConnected) return denied()
    const { left, top, width, height } = this.canvas.getBoundingClientRect()
    const x = Math.round((left + width / 2) * devicePixelRatio)
    const y = Math.round((top + height / 2) * devicePixelRatio)
    const id = crypto.getRandomValues(new Uint32Array(1))[0]!
    const grab: Grab = { id, relative: false, cursor: this.canvas.style.cursor }
    this.grab = grab
    const read = async (first = false) => {
      const motion = await viewportCursor(id, first ? { start: [x, y] } : 'read').catch(() => null)
      if (this.grab !== grab) {
        // Focus or the held button may have gone away before the OS answered.
        if (first && motion) void viewportCursor(id, 'stop').catch(() => {})
        return
      }
      if (!motion || !this.canvas.isConnected) {
        this.stop()
        denied()
        return
      }
      grab.relative = motion === 'relative'
      if (first) {
        this.canvas.style.cursor = 'none'
        ready()
      }
      if (this.grab !== grab) return
      if (motion === 'relative') {
        // Prove the page is still alive. No polling of the last mouse event.
        grab.timer = window.setTimeout(() => void read(), 500)
      } else {
        // Windows recenters once per frame. Ignore the resulting pointer events.
        grab.frame = requestAnimationFrame(() => void read())
        if (motion.delta[0] || motion.delta[1]) this.move(motion.delta)
      }
    }
    void read(true)
  }

  stop() {
    const grab = this.grab
    if (!grab) return
    this.grab = undefined
    this.canvas.style.cursor = grab.cursor
    clearTimeout(grab.timer)
    if (grab.frame !== undefined) cancelAnimationFrame(grab.frame)
    void viewportCursor(grab.id, 'stop').catch(() => {})
  }
}
