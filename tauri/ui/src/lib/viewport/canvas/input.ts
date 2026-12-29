import type { InputEvent, Modifiers } from '../../../bindings/sb-render/presenter'
import type { MouseLook } from './mouse-look'
import { NativeCursor } from './native-cursor'

export interface InputOptions {
  add: (event: InputEvent) => void
  /** Buttons that request relative movement while they are held. */
  lock?: () => readonly number[]
  look?: MouseLook | undefined
}

/** Pixels, lines or pages for one step of the wheel, where the browser doesn't count steps itself. */
const STEP = [100, 3, 1]

/** Hands on what the user does on the canvas. Returns how to stop. */
export function listen(canvas: HTMLCanvasElement, { add, lock = () => [], look }: InputOptions): () => void {
  const stop = new AbortController()
  const on = <K extends keyof HTMLElementEventMap>(name: K, handle: (event: HTMLElementEventMap[K]) => void) =>
    canvas.addEventListener(name, handle, { signal: stop.signal, passive: false })

  let last: [number, number] | undefined
  let pointer: number | undefined
  const held = new Set<string>()
  const buttons = new Set<number>()

  /** The canvas can be drawn in more pixels than it has on the page. */
  const place = (event: MouseEvent): [number, number] => {
    const box = canvas.getBoundingClientRect()
    const scale = devicePixelRatio
    return [(event.clientX - box.left) * scale, (event.clientY - box.top) * scale]
  }
  const isLocked = () => document.pointerLockElement === canvas
  const looksAround = () => lock().some((button) => buttons.has(button))
  const center = (): [number, number] => [
    (canvas.clientWidth * devicePixelRatio) / 2,
    (canvas.clientHeight * devicePixelRatio) / 2,
  ]
  let keys: Modifiers = { ctrl: false, shift: false, alt: false }
  const native = new NativeCursor(canvas, (by) => add({ kind: 'move', at: last ?? center(), by, modifiers: keys }))
  const detach = look?.attach(canvas, clear, native)
  let attempt = 0
  function fallback() {
    if (look?.active || !looksAround() || isLocked() || native.active) return
    let started = false
    // A browser outside the desktop app can still use its ordinary captured drag.
    native.start(
      () => (started = true),
      () => started && letGo(),
    )
  }
  document.addEventListener('pointerlockerror', fallback, { signal: stop.signal })

  on('pointerdown', (event) => {
    canvas.focus({ preventScroll: true })
    pointer = event.pointerId
    capture()
  })
  // Not from the pointer's own events: there a second button comes as a move, and WebKit names buttons in moves that
  // nobody touched. Without `preventDefault` the middle button scrolls and the ones at the side leave the page
  on('mousedown', (event) => {
    event.preventDefault()
    if (look?.active) {
      if (event.button === 0) look.capture()
      return
    }
    last = place(event)
    buttons.add(event.button)
    keys = modifiers(event)
    add({ kind: 'down', button: event.button, at: last, modifiers: keys })
    if (!isLocked() && !native.active && lock().includes(event.button)) {
      if (!canvas.requestPointerLock) return fallback()
      const request = ++attempt
      try {
        void Promise.resolve(canvas.requestPointerLock()).catch(() => request === attempt && fallback())
      } catch {
        fallback()
      }
    }
  })
  on('mouseup', (event) => {
    event.preventDefault()
    release(event.button, event)
  })
  on('pointermove', (event) => {
    keys = modifiers(event)
    if (native.active && !native.relative) return
    const relative = isLocked() || native.relative
    if (!relative && event.buttons === 0) {
      // They were let go where nobody told us
      for (const button of buttons) release(button, event)
    }
    const at = place(event)
    const by: [number, number] = relative
      ? [event.movementX * devicePixelRatio, event.movementY * devicePixelRatio]
      : last
        ? [at[0] - last[0], at[1] - last[1]]
        : [0, 0]
    // A second button also comes as a move
    if (last && !by[0] && !by[1]) return
    if (!relative) last = at
    add({ kind: 'move', at: last ?? at, by, modifiers: keys })
  })
  on('pointercancel', letGo)
  on('lostpointercapture', () => {
    if (native.active && !look?.active && !isLocked()) letGo()
  })
  on('pointerleave', () => {
    if (native.active) return
    last = undefined
    add({ kind: 'leave' })
  })
  on('wheel', (event) => {
    event.preventDefault()
    // Pixels for one step differ between browsers, this doesn't. With shift the wheel scrolls sideways
    const { wheelDeltaX, wheelDeltaY } = event as WheelEvent & { wheelDeltaX?: number; wheelDeltaY?: number }
    const counted = wheelDeltaY || wheelDeltaX
    const steps = counted ? counted / 120 : -(event.deltaY || event.deltaX) / STEP[event.deltaMode]!
    add({ kind: 'wheel', steps, at: place(event), modifiers: modifiers(event) })
  })
  on('keydown', (event) => {
    if (look?.key(event) || (look?.active && !look.captured)) return
    if (event.code === 'Escape' && native.active) {
      event.preventDefault()
      event.stopPropagation()
      letGo()
      return
    }
    // Ctrl slows the camera. Keep Ctrl+S and Ctrl+D away from Save and Duplicate,
    // including repeats and captured drags when the webview denies pointer lock.
    if (looksAround()) {
      event.preventDefault()
      event.stopPropagation()
    }
    // The space bar and the arrows would scroll, tab and alt would go elsewhere, also while they are held
    if (['Space', 'Tab', 'AltLeft'].includes(event.code) || event.code.startsWith('Arrow')) event.preventDefault()
    if (event.repeat || held.has(event.code)) return
    held.add(event.code)
    add({ kind: 'keyDown', code: event.code, modifiers: keyModifiers(event) })
  })
  on('keyup', (event) => {
    // On macOS the others say nothing when they are let go while this one is held
    const codes = event.code.startsWith('Meta') ? [...held] : [event.code]
    for (const code of codes) {
      if (held.delete(code)) add({ kind: 'keyUp', code, modifiers: keyModifiers(event) })
    }
  })
  on('blur', letGo)
  function cancel() {
    if (look?.active || native.active || looksAround()) letGo()
  }
  window.addEventListener('blur', cancel, { signal: stop.signal })
  window.addEventListener('pagehide', cancel, { signal: stop.signal })
  document.addEventListener('visibilitychange', () => document.hidden && cancel(), { signal: stop.signal })
  canvas.addEventListener('webglcontextlost', cancel, { signal: stop.signal })
  on('contextmenu', (event) => event.preventDefault())
  document.addEventListener(
    'pointerlockchange',
    () => {
      if (isLocked()) {
        native.stop()
        // The button was let go before the pointer was locked
        if (!look?.active && !looksAround()) document.exitPointerLock()
      } else if (buttons.size && !capture()) {
        // After Escape the button can be let go outside of the canvas
        letGo()
      }
    },
    { signal: stop.signal },
  )

  /** So that moves go on outside of the canvas, and letting go is told. */
  function capture(): boolean {
    try {
      canvas.setPointerCapture(pointer!)
      return true
    } catch {
      return false
    }
  }

  function release(button: number, event: MouseEvent) {
    if (!buttons.delete(button)) return
    add({
      kind: 'up',
      button,
      at: ((isLocked() || native.active) && last) || place(event),
      modifiers: modifiers(event),
    })
    if (!look?.active && !looksAround()) {
      attempt++
      native.stop()
      if (isLocked()) document.exitPointerLock()
    }
  }

  function letGo() {
    if (look?.active) return look.pause()
    if (isLocked()) document.exitPointerLock()
    clear()
  }

  function clear() {
    attempt++
    native.stop()
    held.clear()
    buttons.clear()
    last = undefined
    add({ kind: 'blur' })
  }

  /** While such a key goes up, WebKit still says that it is down. */
  function keyModifiers(event: KeyboardEvent): Modifiers {
    const said = modifiers(event)
    const isHeld = (name: string) => held.has(`${name}Left`) || held.has(`${name}Right`)
    if (/^(Control|Meta)/.test(event.code)) said.ctrl = isHeld('Control') || isHeld('Meta')
    if (event.code.startsWith('Shift')) said.shift = isHeld('Shift')
    if (event.code.startsWith('Alt')) said.alt = isHeld('Alt')
    return said
  }

  return () => {
    stop.abort()
    attempt++
    native.stop()
    detach?.()
    if (isLocked()) document.exitPointerLock()
  }
}

/** Command counts as Ctrl, with which a Mac makes a right click. */
function modifiers(event: MouseEvent | KeyboardEvent): Modifiers {
  return { ctrl: event.ctrlKey || event.metaKey, shift: event.shiftKey, alt: event.altKey }
}
