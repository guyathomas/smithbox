import { expect, vi } from 'vitest'
import { cdp } from 'vitest/browser'
const tell = (name: string, args = {}) =>
  (cdp() as { send(name: string, args: object): Promise<unknown> }).send(name, args)

const BUTTONS = { none: 0, left: 1, right: 2, middle: 4 }

/** `x` and `y` are on the canvas. The tests run in a frame of a larger page. */
export async function mouse(
  type: 'mouseMoved' | 'mousePressed' | 'mouseReleased' | 'mouseWheel',
  [x, y]: [number, number],
  button: keyof typeof BUTTONS = 'none',
  more = {},
) {
  const frame = window.frameElement!.getBoundingClientRect()
  const scale = frame.width / innerWidth
  await tell('Input.dispatchMouseEvent', {
    type,
    x: frame.x + (10 + x) * scale,
    y: frame.y + (20 + y) * scale,
    button,
    buttons: type === 'mouseReleased' ? 0 : BUTTONS[button],
    clickCount: button !== 'none' && type !== 'mouseMoved' ? 1 : 0,
    ...more,
  })
}

export const key = (type: 'keyDown' | 'keyUp', code: string, more = {}) =>
  tell('Input.dispatchKeyEvent', { type, code, key: code, ...more })

let nativeLock: boolean | undefined

/** Probe with a real click before installing the listeners. A Mac test browser
 * can deny every lock. Only then supply its async lock notifications here.
 * The mouse, capture, keyboard and movement deltas still come from Chromium. */
export async function preparePointerLock(canvas: HTMLCanvasElement) {
  if (!navigator.platform.startsWith('Mac') || nativeLock) return
  if (nativeLock === undefined) {
    await mouse('mousePressed', [10, 10], 'left')
    await mouse('mouseReleased', [10, 10], 'left')
    try {
      await canvas.requestPointerLock()
      nativeLock = true
    } catch {
      nativeLock = false
    }
    if (nativeLock) {
      document.exitPointerLock()
      await vi.waitFor(() => expect(document.pointerLockElement).toBe(null))
      return
    }
  }
  let locked = false
  const change = (value: boolean) => {
    locked = value
    document.dispatchEvent(new Event('pointerlockchange'))
  }
  vi.spyOn(document, 'pointerLockElement', 'get').mockImplementation(() => (locked ? canvas : null))
  vi.spyOn(canvas, 'requestPointerLock').mockImplementation(() => Promise.resolve().then(() => change(true)))
  vi.spyOn(document, 'exitPointerLock').mockImplementation(() => queueMicrotask(() => change(false)))
}
