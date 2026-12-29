/** A walking viewport holds the pointer without holding a button. The browser owns
 * the lock, so only a pointerlockchange can start sending movement to the player. */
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
  private waiting = false
  private locked = false

  get active() {
    return !!this.session
  }

  get captured() {
    return this.locked
  }

  attach(canvas: HTMLCanvasElement, clear: () => void) {
    this.canvas = canvas
    this.clear = clear
    const controller = new AbortController()
    const { signal } = controller
    const pause = () => this.pause()
    window.addEventListener('blur', pause, { signal })
    canvas.addEventListener('blur', pause, { signal })
    canvas.addEventListener('pointercancel', pause, { signal })
    canvas.addEventListener('webglcontextlost', pause, { signal })
    document.addEventListener(
      'visibilitychange',
      () => {
        if (document.hidden) pause()
      },
      { signal },
    )
    document.addEventListener('pointerlockerror', () => this.refused(), { signal })
    document.addEventListener(
      'pointerlockchange',
      () => {
        if (!this.session) return
        if (document.pointerLockElement === canvas) {
          if (!this.waiting && !this.locked) {
            document.exitPointerLock()
            return
          }
          this.waiting = false
          if (!this.locked) {
            this.locked = true
            this.session.changed(true)
          }
        } else if (this.locked) {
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
      old?.exit()
    }
  }

  /** Call while the initiating click still has user activation. */
  begin(session: LookSession) {
    this.end()
    this.session = session
    this.capture()
  }

  capture() {
    const { canvas, session } = this
    if (!session || this.waiting || this.locked) return
    this.waiting = true
    if (!canvas || !canvas.isConnected || !canvas.requestPointerLock) {
      this.refused()
      return
    }
    canvas.focus({ preventScroll: true })
    try {
      void Promise.resolve(canvas.requestPointerLock()).then(
        () => {
          // The viewport may have been removed (and all its listeners aborted) during the request.
          if (this.canvas !== canvas && document.pointerLockElement === canvas) document.exitPointerLock()
        },
        () => {
          if (this.session === session) this.refused()
        },
      )
    } catch {
      this.refused()
    }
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
