import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { mouse, key, preparePointerLock } from './browser-input'
import type { InputEvent } from '../../../../bindings/sb-render/presenter'
import { listen } from '../input'

// Real input, sent to the browser as if by a mouse and a keyboard. What only WebKit does is made up

let canvas: HTMLCanvasElement
let events: InputEvent[]
let stop: () => void

const none = { ctrl: false, shift: false, alt: false }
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

test('a drag goes on outside of the canvas, also with a second button', async () => {
  await mouse('mouseMoved', [50, 50])
  await mouse('mousePressed', [50, 50], 'left')
  await mouse('mousePressed', [50, 50], 'middle', { buttons: 5 })
  await mouse('mouseReleased', [50, 50], 'middle', { buttons: 1 })
  await mouse('mouseMoved', [260, 60], 'left')
  await mouse('mouseReleased', [260, 60], 'left')
  expect(short()).toEqual(['move', 'down 0', 'down 1', 'up 1', 'move', 'up 0', 'leave'])
  expect(events[0]).toEqual({ kind: 'move', at: [50, 50], by: [0, 0], modifiers: none })
  expect(events[4]).toEqual({ kind: 'move', at: [260, 60], by: [210, 10], modifiers: none })
  expect(events[5]).toMatchObject({ at: [260, 60] })
})

test('the pointer is locked while the user looks around', async () => {
  await mouse('mouseMoved', [50, 50])
  await mouse('mousePressed', [50, 50], 'right')
  await vi.waitFor(() => expect(document.pointerLockElement).toBe(canvas))
  await mouse('mouseMoved', [60, 55], 'right')
  await mouse('mouseReleased', [60, 55], 'right')
  await vi.waitFor(() => expect(document.pointerLockElement).toBe(null))
  expect(short()).toEqual(['move', 'down 2', 'move', 'up 2'])
  expect(events[2]).toEqual({ kind: 'move', at: [50, 50], by: [10, 5], modifiers: none })
  expect(events[3]).toMatchObject({ at: [50, 50] })
})

test.each(['locked', 'denied'])('camera movement cannot save or duplicate while pointer lock is %s', async (mode) => {
  if (mode === 'denied') vi.spyOn(canvas, 'requestPointerLock').mockRejectedValue(new DOMException('Denied'))
  const prevented: boolean[] = []
  canvas.addEventListener('keydown', (event) => prevented.push(event.defaultPrevented))
  const shortcuts: string[] = []
  const shell = (event: KeyboardEvent) => {
    if (event.ctrlKey && !event.defaultPrevented) shortcuts.push(event.code)
    event.preventDefault()
  }
  window.addEventListener('keydown', shell)
  try {
    await mouse('mousePressed', [50, 50], 'right')
    await vi.waitFor(() => expect(document.pointerLockElement).toBe(mode === 'locked' ? canvas : null))
    for (const code of ['KeyS', 'KeyD']) {
      await key('keyDown', code, { modifiers: 2 })
      await key('keyDown', code, { modifiers: 2, autoRepeat: true })
      await key('keyUp', code, { modifiers: 2 })
    }
    await mouse('mouseReleased', [50, 50], 'right')
    expect(short().filter((event) => event.startsWith('key'))).toEqual([
      'keyDown KeyS',
      'keyUp KeyS',
      'keyDown KeyD',
      'keyUp KeyD',
    ])
    expect(events.filter((event) => event.kind === 'keyDown').map((event) => event.modifiers.ctrl)).toEqual([
      true,
      true,
    ])
    expect(shortcuts).toEqual([])
    expect(prevented).toEqual([true, true, true, true])
    await key('keyDown', 'KeyS', { modifiers: 2 })
    await key('keyUp', 'KeyS', { modifiers: 2 })
    expect(shortcuts).toEqual(['KeyS'])
  } finally {
    window.removeEventListener('keydown', shell)
  }
})

test.each(['throws', 'rejects'])('a captured drag continues outside when pointer lock %s', async (how) => {
  const lock = vi.spyOn(canvas, 'requestPointerLock').mockImplementation(() => {
    const error = new DOMException('Denied', 'NotAllowedError')
    if (how === 'throws') throw error
    return Promise.reject(error)
  })
  await mouse('mouseMoved', [50, 50])
  await mouse('mousePressed', [50, 50], 'right')
  await mouse('mouseMoved', [260, 60], 'right')
  await mouse('mouseReleased', [260, 60], 'right')
  expect(lock).toHaveBeenCalledOnce()
  expect(document.pointerLockElement).toBe(null)
  expect(short()).toEqual(['move', 'down 2', 'move', 'up 2', 'leave'])
  expect(events[2]).toEqual({ kind: 'move', at: [260, 60], by: [210, 10], modifiers: none })
  expect(events[3]).toMatchObject({ at: [260, 60] })
})

test('a short click does not leave the pointer locked', async () => {
  const locked = vi.fn()
  const look = () => locked(document.pointerLockElement === canvas)
  document.addEventListener('pointerlockchange', look, { capture: true })
  await mouse('mouseMoved', [50, 50])
  for (let i = 0; i < 5; i++) {
    await Promise.all([mouse('mousePressed', [50, 50], 'right'), mouse('mouseReleased', [50, 50], 'right')])
    await pause(100)
    expect(document.pointerLockElement).toBe(null)
  }
  document.removeEventListener('pointerlockchange', look, { capture: true })
  // It was, for a moment
  expect(locked).toHaveBeenCalledWith(true)
})

test('a button is let go outside after the browser ended the lock', async () => {
  await mouse('mouseMoved', [50, 50])
  await mouse('mousePressed', [50, 50], 'right')
  await vi.waitFor(() => expect(document.pointerLockElement).toBe(canvas))
  // As Escape does
  document.exitPointerLock()
  await vi.waitFor(() => expect(document.pointerLockElement).toBe(null))
  await mouse('mouseMoved', [270, 60], 'right')
  await mouse('mouseReleased', [270, 60], 'right')
  await vi.waitFor(() => expect(short()).toContain('up 2'))
  await mouse('mouseMoved', [50, 50])
  expect(short().filter((kind) => kind.startsWith('up'))).toEqual(['up 2'])
})

test('all is in pixels of the screen', async () => {
  vi.stubGlobal('devicePixelRatio', 2)
  await mouse('mouseMoved', [50, 50])
  await mouse('mousePressed', [50, 50], 'right')
  await vi.waitFor(() => expect(document.pointerLockElement).toBe(canvas))
  await mouse('mouseMoved', [60, 55], 'right')
  await mouse('mouseReleased', [60, 55], 'right')
  await mouse('mousePressed', [60, 55], 'left')
  await mouse('mouseMoved', [70, 60], 'left')
  await mouse('mouseReleased', [70, 60], 'left')
  vi.unstubAllGlobals()
  const moves = events.filter((event) => event.kind === 'move').slice(1)
  expect(moves.map((event) => event.by)).toEqual([
    [20, 10],
    [20, 10],
  ])
  expect(moves[1]!.at).toEqual([140, 120])
})

test('one notch of the wheel is one step', async () => {
  await mouse('mouseWheel', [20, 30], 'none', { deltaX: 0, deltaY: -120, modifiers: 2 })
  await vi.waitFor(() => expect(short()).toContain('wheel'))
  const wheel = events.find((event) => event.kind === 'wheel')
  expect(wheel).toEqual({ kind: 'wheel', steps: 1, at: [20, 30], modifiers: { ...none, ctrl: true } })
})

test('a key that is held is told once, and stays with the canvas', async () => {
  const next = document.createElement('input')
  document.body.append(next)
  canvas.focus()
  await key('keyDown', 'Tab', { windowsVirtualKeyCode: 9 })
  for (let i = 0; i < 3; i++) await key('keyDown', 'Tab', { windowsVirtualKeyCode: 9, autoRepeat: true })
  expect(document.activeElement).toBe(canvas)
  await key('keyUp', 'Tab', { windowsVirtualKeyCode: 9 })
  expect(short()).toEqual(['keyDown Tab', 'keyUp Tab'])
  next.focus()
  expect(short().at(-1)).toBe('blur')
  next.remove()
})

/** What WebKit sends, as it was seen in WebKitGTK 2.52. */
const pointer = (type: string, button: number, buttons: number, x: number, moved = {}) =>
  canvas.dispatchEvent(new PointerEvent(type, { button, buttons, clientX: x, clientY: 60, pointerId: 1, ...moved }))
const click = (type: string, button: number, x: number) =>
  canvas.dispatchEvent(new MouseEvent(type, { button, clientX: x, clientY: 60 }))

test('WebKit names buttons in moves that did nothing', () => {
  vi.spyOn(canvas, 'setPointerCapture').mockImplementation(() => {})
  pointer('pointerdown', 1, 4, 60)
  click('mousedown', 1, 60)
  pointer('pointermove', 0, 5, 60)
  click('mousedown', 0, 60)
  pointer('pointermove', 0, 5, 65)
  pointer('pointermove', 0, 4, 65)
  click('mouseup', 0, 65)
  pointer('pointermove', 1, 4, 75)
  pointer('pointerup', 1, 0, 75)
  click('mouseup', 1, 75)
  expect(short()).toEqual(['down 1', 'down 0', 'move', 'up 0', 'move', 'up 1'])
})

test('a button that was let go unseen is let go with the next move', () => {
  click('mousedown', 0, 60)
  pointer('pointermove', -1, 0, 70)
  expect(short()).toEqual(['down 0', 'up 0', 'move'])
})

test('modifiers follow their keys, and Meta lets the others go', () => {
  const press = (type: string, code: string, more = {}) =>
    canvas.dispatchEvent(new KeyboardEvent(type, { code, ...more }))
  press('keydown', 'KeyW')
  press('keydown', 'ShiftLeft')
  // WebKitGTK still says that it is held
  press('keyup', 'ShiftLeft', { shiftKey: true })
  press('keydown', 'MetaLeft', { metaKey: true })
  press('keyup', 'MetaLeft')
  expect(short()).toEqual([
    'keyDown KeyW',
    'keyDown ShiftLeft',
    'keyUp ShiftLeft',
    'keyDown MetaLeft',
    'keyUp KeyW',
    'keyUp MetaLeft',
  ])
  expect(events.map((event) => 'modifiers' in event && event.modifiers.shift)).toEqual([
    false,
    true,
    false,
    false,
    false,
    false,
  ])
})

test('it stops', async () => {
  await mouse('mouseMoved', [50, 50])
  await mouse('mousePressed', [50, 50], 'right')
  await vi.waitFor(() => expect(document.pointerLockElement).toBe(canvas))
  events = []
  stop()
  await vi.waitFor(() => expect(document.pointerLockElement).toBe(null))
  await mouse('mouseReleased', [50, 50], 'right')
  await mouse('mouseMoved', [60, 50])
  expect(events).toEqual([])
})

test('Command counts as Ctrl, with which a Mac makes a right click', () => {
  const said = () => events.map((event) => ('modifiers' in event ? event.modifiers.ctrl : undefined))
  canvas.dispatchEvent(new MouseEvent('mousedown', { button: 0, metaKey: true, cancelable: true }))
  canvas.dispatchEvent(new KeyboardEvent('keydown', { code: 'MetaLeft', metaKey: true }))
  // WebKit still says that it is down
  canvas.dispatchEvent(new KeyboardEvent('keyup', { code: 'MetaLeft', metaKey: true }))
  expect(said()).toEqual([true, true, false])
})
