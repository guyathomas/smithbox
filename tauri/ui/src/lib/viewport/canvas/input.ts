import type { InputEvent, Modifiers } from '../../../bindings/sb-render/presenter'

export interface InputOptions {
  add: (event: InputEvent) => void
  /** While one of these buttons is held the pointer is hidden and can move without end, to look around. */
  lock?: readonly number[]
}

/** Browsers count 100 pixels, or 3 lines, for one step of the wheel. */
const STEP = [100, 3, 1]

/** Hands on what the user does on the canvas. Returns how to stop. */
export function listen(canvas: HTMLCanvasElement, { add, lock = [] }: InputOptions): () => void {
  const stop = new AbortController()
  const on = <K extends keyof HTMLElementEventMap>(name: K, handle: (event: HTMLElementEventMap[K]) => void) =>
    canvas.addEventListener(name, handle, { signal: stop.signal, passive: false })

  let last: [number, number] | undefined
  const held = new Set<string>()
  const buttons = new Set<number>()

  /** The canvas can be drawn in more pixels than it has on the page. */
  const place = (event: MouseEvent): [number, number] => {
    const box = canvas.getBoundingClientRect()
    const scale = devicePixelRatio
    return [(event.clientX - box.left) * scale, (event.clientY - box.top) * scale]
  }
  const isLocked = () => document.pointerLockElement === canvas

  on('pointerdown', (event) => {
    canvas.focus({ preventScroll: true })
    // It goes on outside of the canvas, and the button is let go there
    canvas.setPointerCapture(event.pointerId)
    last = place(event)
    press(event)
    if (lock.includes(event.button)) {
      // It may be refused, and then the pointer stays as it is
      void Promise.resolve(canvas.requestPointerLock()).catch(() => {})
    }
  })
  on('pointermove', (event) => {
    // A second button that goes down or up while one is held comes as a move
    if (event.button !== -1) return buttons.has(event.button) ? release(event) : press(event)
    const at = place(event)
    const by: [number, number] = isLocked()
      ? [event.movementX, event.movementY]
      : last
        ? [at[0] - last[0], at[1] - last[1]]
        : [0, 0]
    if (!isLocked()) last = at
    add({ kind: 'move', at: last ?? at, by, modifiers: modifiers(event) })
  })
  on('pointerup', release)
  on('pointercancel', letGo)
  on('pointerleave', () => {
    last = undefined
    add({ kind: 'leave' })
  })
  on('wheel', (event) => {
    event.preventDefault()
    // With shift the wheel scrolls sideways
    const way = event.deltaY || event.deltaX
    add({ kind: 'wheel', steps: -way / STEP[event.deltaMode]!, at: place(event), modifiers: modifiers(event) })
  })
  on('keydown', (event) => {
    if (event.repeat || held.has(event.code)) return
    held.add(event.code)
    add({ kind: 'keyDown', code: event.code, modifiers: modifiers(event) })
    // The space bar and the arrows would scroll, tab and alt would go elsewhere
    if (['Space', 'Tab', 'AltLeft'].includes(event.code) || event.code.startsWith('Arrow')) event.preventDefault()
  })
  on('keyup', (event) => {
    if (held.delete(event.code)) add({ kind: 'keyUp', code: event.code, modifiers: modifiers(event) })
  })
  on('blur', letGo)
  on('contextmenu', (event) => event.preventDefault())

  function press(event: PointerEvent) {
    buttons.add(event.button)
    add({ kind: 'down', button: event.button, at: place(event), modifiers: modifiers(event) })
  }

  function release(event: PointerEvent) {
    if (!buttons.delete(event.button)) return
    add({ kind: 'up', button: event.button, at: last ?? place(event), modifiers: modifiers(event) })
    if (isLocked() && !lock.some((button) => buttons.has(button))) document.exitPointerLock()
  }

  function letGo() {
    held.clear()
    buttons.clear()
    if (isLocked()) document.exitPointerLock()
    add({ kind: 'blur' })
  }

  return () => {
    stop.abort()
    if (isLocked()) document.exitPointerLock()
  }
}

function modifiers(event: MouseEvent | KeyboardEvent): Modifiers {
  return { ctrl: event.ctrlKey, shift: event.shiftKey, alt: event.altKey }
}
