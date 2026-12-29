import type { NativeCursor } from './native-cursor'

/** A walking viewport holds the pointer without holding a button. Start moving
 * only after the webview or the native window has confirmed the grab. */
export interface LookSession {
  changed: (captured: boolean) => void
  exit: () => void
  releaseKey: (event: KeyboardEvent) => boolean
  refused?: () => void
}

export class MouseLook {
  private canvas?: HTMLCanvasElement
  private session?: LookSession
  private clear?: () => void
  private native?: NativeCursor
  private attempt = 0
  private waiting = false
  private locked = false

  get active() {
    return !!this.session
  }

  get captured() {
    return this.locked
  }

  attach(canvas: HTMLCanvasElement, clear: () => void, native: NativeCursor) {
    this.canvas = canvas
    this.clear = clear
    this.native = native
    const controller = new AbortController()
    const { signal } = controller
    document.addEventListener('pointerlockerror', () => this.fallback(), { signal })
    document.addEventListener(
      'pointerlockchange',
      () => {
        if (!this.session) return
        if (document.pointerLockElement === canvas) {
          native.stop()
          if (!this.waiting && !this.locked) {
            document.exitPointerLock()
            return
          }
          this.waiting = false
          if (!this.locked) {
            this.locked = true
            this.session.changed(true)
          }
        } else if (this.locked && !native.active) {
          this.pause()
        }
      },
      { signal },
    )
    return () => {
      controller.abort()
      if (this.canvas !== canvas) return
      const old = this.session
      this.end()
      this.canvas = undefined
      this.clear = undefined
      this.native = undefined
      old?.exit()
    }
  }

  /** Call while the initiating click still has user activation. */
  begin(session: LookSession) {
    this.end()
    if (this.native?.active) this.clear?.()
    this.session = session
    this.capture()
  }

  capture() {
    const { canvas, session } = this
    if (!session || this.waiting || this.locked) return
    this.waiting = true
    if (!canvas || !canvas.isConnected) {
      this.refused()
      return
    }
    canvas.focus({ preventScroll: true })
    if (!canvas.requestPointerLock) return this.fallback()
    const request = ++this.attempt
    try {
      void Promise.resolve(canvas.requestPointerLock()).then(
        () => {
          // The viewport may have been removed (and all its listeners aborted) during the request.
          if (this.canvas !== canvas && document.pointerLockElement === canvas) document.exitPointerLock()
        },
        () => {
          if (this.session === session && request === this.attempt) this.fallback()
        },
      )
    } catch {
      this.fallback()
    }
  }

  private fallback() {
    if (!this.waiting || this.native?.active) return
    if (!this.native) return this.refused()
    this.native.start(
      () => {
        this.waiting = false
        this.locked = true
        this.session?.changed(true)
      },
      () => (this.locked ? this.pause() : this.refused()),
    )
  }

  private refused() {
    if (!this.waiting) return
    this.waiting = false
    this.session?.refused?.()
  }

  key(event: KeyboardEvent) {
    if (!this.session) return false
    if (event.code === 'Escape' || this.session.releaseKey(event)) {
      if (!event.repeat) {
        if (this.locked || this.waiting) this.pause()
        else this.session.exit()
      }
      event.preventDefault()
      event.stopPropagation()
      return true
    }
    // Shell shortcuts must not also edit a map while the user is moving.
    if (this.locked) {
      event.preventDefault()
      event.stopPropagation()
    }
    return false
  }

  pause() {
    if (!this.session) return
    this.attempt++
    this.native?.stop()
    this.waiting = false
    const was = this.locked
    this.locked = false
    if (this.canvas && document.pointerLockElement === this.canvas) document.exitPointerLock()
    if (was) {
      this.clear?.()
      this.session.changed(false)
    }
  }

  end() {
    this.pause()
    this.session = undefined
  }
}
