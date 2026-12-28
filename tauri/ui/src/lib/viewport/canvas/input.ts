import type { InputEvent, Modifiers } from '../../../bindings/sb-render/presenter'
import type { MouseLook } from './mouse-look'

export interface InputOptions {
  add: (event: InputEvent) => void
  /**
   * While one of these buttons is held the pointer is hidden and can move without end, to look around. macOS refuses
   * that, and there it ends at the edge of the screen.
   */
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
  const detach = look?.attach(canvas, clear)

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
    add({ kind: 'down', button: event.button, at: last, modifiers: modifiers(event) })
    if (!isLocked() && lock().includes(event.button) && canvas.requestPointerLock) {
      // When a webview denies the lock, keep the ordinary captured drag.
      try {
        void Promise.resolve(canvas.requestPointerLock()).catch(() => {})
      } catch {
        // Older implementations can throw before they return a promise.
      }
    }
  })
  on('mouseup', (event) => {
    event.preventDefault()
    release(event.button, event)
  })
  on('pointermove', (event) => {
    if (!isLocked() && event.buttons === 0) {
      // They were let go where nobody told us
      for (const button of buttons) release(button, event)
    }
    const at = place(event)
    const by: [number, number] = isLocked()
      ? [event.movementX * devicePixelRatio, event.movementY * devicePixelRatio]
      : last
        ? [at[0] - last[0], at[1] - last[1]]
        : [0, 0]
    // A second button also comes as a move
    if (last && !by[0] && !by[1]) return
    if (!isLocked()) last = at
    add({ kind: 'move', at: last ?? at, by, modifiers: modifiers(event) })
  })
  on('pointercancel', letGo)
  on('pointerleave', () => {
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
  on('contextmenu', (event) => event.preventDefault())
  document.addEventListener(
    'pointerlockchange',
    () => {
      if (isLocked()) {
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
    add({ kind: 'up', button, at: (isLocked() && last) || place(event), modifiers: modifiers(event) })
    if (isLocked() && !look?.active && !looksAround()) document.exitPointerLock()
  }

  function letGo() {
    if (look?.active && !look.captured) return
    if (isLocked()) document.exitPointerLock()
    clear()
  }

  function clear() {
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
    detach?.()
    if (isLocked()) document.exitPointerLock()
  }
}

/** Command counts as Ctrl, with which a Mac makes a right click. */
function modifiers(event: MouseEvent | KeyboardEvent): Modifiers {
  return { ctrl: event.ctrlKey || event.metaKey, shift: event.shiftKey, alt: event.altKey }
}
