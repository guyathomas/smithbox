import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { mouse, key, preparePointerLock } from './browser-input'
import type { InputEvent } from '../../../../bindings/sb-render/presenter'
import { listen } from '../input'
import { MouseLook } from '../mouse-look'

// Real input, sent to the browser as if by a mouse and a keyboard. What only WebKit does is made up

let canvas: HTMLCanvasElement
let events: InputEvent[]
let stop: () => void

const pause = (time: number) => new Promise((resolve) => setTimeout(resolve, time))
/** Events in short: their kind, and the button or the key. */
const short = () =>
  events.map((event) => {
    if ('button' in event) return `${event.kind} ${event.button}`
    return 'code' in event ? `${event.kind} ${event.code}` : event.kind
  })

beforeEach(async () => {
  canvas = document.createElement('canvas')
  canvas.tabIndex = 0
  canvas.style.cssText = 'position: fixed; left: 10px; top: 20px; width: 200px; height: 100px; outline: none'
  document.body.append(canvas)
  await preparePointerLock(canvas)
  events = []
  stop = listen(canvas, { add: (event) => events.push(event), lock: () => [2] })
})

afterEach(async () => {
  stop()
  canvas.remove()
  vi.restoreAllMocks()
  await vi.waitFor(() => expect(document.pointerLockElement).toBe(null))
})

function walk() {
  stop()
  const look = new MouseLook()
  const changed = vi.fn()
  const exit = vi.fn()
  const refused = vi.fn()
  stop = listen(canvas, { add: (e) => events.push(e), look })
  const begin = () => look.begin({ changed, exit, refused, releaseKey: (e) => e.code === 'KeyP' })
  return { look, changed, exit, refused, begin }
}

test('first person holds the pointer after a click, releases the keys on pause and permits a second click', async () => {
  const { look, changed, exit, begin } = walk()
  canvas.addEventListener('mouseup', begin, { once: true })
  await mouse('mousePressed', [50, 50], 'left')
  await mouse('mouseReleased', [50, 50], 'left')
  await vi.waitFor(() => expect(look.captured).toBe(true))
  expect(changed).toHaveBeenLastCalledWith(true)
  events = []
  await key('keyDown', 'KeyW')
  expect(short()).toContain('keyDown KeyW')
  canvas.dispatchEvent(new KeyboardEvent('keydown', { code: 'KeyP', bubbles: true }))
  await vi.waitFor(() => expect(document.pointerLockElement).toBe(null))
  expect(short()).toContain('blur')
  expect(short()).not.toContain('keyDown KeyP')
  expect(changed).toHaveBeenLastCalledWith(false)
  expect(exit).not.toHaveBeenCalled()
  await key('keyUp', 'KeyW')
  // Send the pointer back into the canvas after the browser restored its pre-lock position.
  await mouse('mouseMoved', [45, 44])
  await mouse('mousePressed', [50, 50], 'left')
  await mouse('mouseReleased', [50, 50], 'left')
  await vi.waitFor(() => expect(look.captured).toBe(true))
  window.dispatchEvent(new Event('blur'))
  await vi.waitFor(() => expect(document.pointerLockElement).toBe(null))
  expect(look.captured).toBe(false)
  canvas.dispatchEvent(new KeyboardEvent('keydown', { code: 'Escape' }))
  expect(exit).toHaveBeenCalledOnce()
  look.end()
  expect(look.active).toBe(false)
})

test('first person gracefully pauses on a denied request or detached canvas', async () => {
  const { look, changed, exit, refused, begin } = walk()
  vi.spyOn(canvas, 'requestPointerLock').mockRejectedValue(new Error('Denied'))
  begin()
  await vi.waitFor(() => expect(refused).toHaveBeenCalledOnce())
  expect(changed).not.toHaveBeenCalled()
  expect(look.captured).toBe(false)
  stop()
  expect(exit).toHaveBeenCalledOnce()
  expect(look.active).toBe(false)
})

test('a late first person lock is released when the tool closes', async () => {
  const { look, changed, begin } = walk()
  canvas.addEventListener(
    'mouseup',
    () => {
      begin()
      look.end()
    },
    { once: true },
  )
  await mouse('mousePressed', [50, 50], 'left')
  await mouse('mouseReleased', [50, 50], 'left')
  await pause(50)
  expect(document.pointerLockElement).toBe(null)
  expect(changed).not.toHaveBeenCalled()
})
