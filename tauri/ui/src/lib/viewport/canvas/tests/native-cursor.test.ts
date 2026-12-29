import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import type { InputEvent } from '../../../../bindings/sb-render/presenter'
import type { viewportCursor } from '$lib/api/tauri'
import { listen } from '../input'
import { MouseLook } from '../mouse-look'

type Action = Parameters<typeof viewportCursor>[1]
type Motion = Awaited<ReturnType<typeof viewportCursor>>

let canvas: HTMLCanvasElement
let events: InputEvent[]
let stop: () => void
let look: MouseLook

beforeEach(() => {
  canvas = document.createElement('canvas')
  canvas.tabIndex = 0
  canvas.style.cssText = 'position: fixed; left: 10px; top: 20px; width: 200px; height: 100px; cursor: crosshair'
  document.body.append(canvas)
  vi.spyOn(canvas, 'requestPointerLock').mockRejectedValue(new Error('Denied'))
  events = []
  look = new MouseLook()
  stop = listen(canvas, { add: (event) => events.push(event), lock: () => [2], look })
})

afterEach(() => {
  stop()
  canvas.remove()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

function desktop(result: (action: Action) => Motion | Promise<Motion>) {
  const requests: { id: number; action: Action }[] = []
  vi.stubGlobal('__TAURI_INTERNALS__', {
    invoke(command: string, request: (typeof requests)[number]) {
      expect(command).toBe('viewport_cursor')
      requests.push(request)
      return request.action === 'stop' ? null : result(request.action)
    },
  })
  return requests
}

const button = (type: string) => canvas.dispatchEvent(new MouseEvent(type, { button: 2, clientX: 60, clientY: 50 }))
const move = (movementX: number) =>
  canvas.dispatchEvent(new PointerEvent('pointermove', { clientX: 110, clientY: 70, buttons: 2, movementX }))
const moves = () => events.filter((event) => event.kind === 'move')
const hidden = () => vi.waitFor(() => expect(canvas.style.cursor).toBe('none'))

test('a detached macOS pointer delivers every relative event once at display scale', async () => {
  vi.stubGlobal('devicePixelRatio', 2)
  const requests = desktop(() => 'relative')
  button('mousedown')
  document.dispatchEvent(new Event('pointerlockerror'))
  await hidden()
  expect(requests.map((it) => it.action)).toEqual([{ start: [220, 140] }])
  move(3)
  move(6)
  button('mouseup')
  expect(moves().map((it) => [it.at, it.by])).toEqual([
    [
      [100, 60],
      [6, 0],
    ],
    [
      [100, 60],
      [12, 0],
    ],
  ])
  expect(requests.at(-1)).toEqual({ id: requests[0]!.id, action: 'stop' })
  expect(canvas.style.cursor).toBe('crosshair')
})

test('Windows ignores synthetic recenter events and a late read after Escape', async () => {
  let finish: ((motion: Motion) => void) | undefined
  let reads = 0
  const requests = desktop((action) => {
    if (action !== 'read') return { delta: [0, 0] }
    if (++reads === 1) return { delta: [7, -5] }
    return new Promise((resolve) => (finish = resolve))
  })
  button('mousedown')
  await vi.waitFor(() => expect(finish).toBeDefined())
  move(-7)
  canvas.dispatchEvent(new KeyboardEvent('keydown', { code: 'Escape' }))
  finish!({ delta: [9, 9] })
  await new Promise(requestAnimationFrame)
  expect(moves().map((it) => it.by)).toEqual([[7, -5]])
  expect(events.at(-1)?.kind).toBe('blur')
  expect(requests.at(-1)?.action).toBe('stop')
  expect(canvas.style.cursor).toBe('crosshair')
})

test('a window that cannot grab keeps an ordinary drag and reports first-person refusal', async () => {
  const requests = desktop(() => null)
  button('mousedown')
  await vi.waitFor(() => expect(requests.at(-1)?.action).toBe('stop'))
  move(3)
  button('mouseup')
  expect(moves().map((it) => it.by)).toEqual([[50, 20]])
  const refused = vi.fn()
  look.begin({ changed: vi.fn(), exit: vi.fn(), refused, releaseKey: () => false })
  await vi.waitFor(() => expect(refused).toHaveBeenCalledOnce())
  expect(look.captured).toBe(false)
})

test('a desktop grab ending outside the page pauses first person', async () => {
  desktop((action) => (action === 'read' ? null : { delta: [0, 0] }))
  const changed = vi.fn()
  look.begin({ changed, exit: vi.fn(), releaseKey: () => false })
  await vi.waitFor(() => expect(changed.mock.calls).toEqual([[true], [false]]))
  expect(look.captured).toBe(false)
  expect(canvas.style.cursor).toBe('crosshair')
})

test('losing pointer capture cancels a held native drag', async () => {
  const requests = desktop(() => 'relative')
  button('mousedown')
  await hidden()
  canvas.dispatchEvent(new PointerEvent('lostpointercapture'))
  expect(requests.at(-1)?.action).toBe('stop')
  expect(events.at(-1)?.kind).toBe('blur')
})

test.each(['blur', 'pointercancel', 'webglcontextlost', 'pagehide'])(
  'first person pauses and restores the pointer on %s',
  async (reason) => {
    Object.defineProperty(canvas, 'requestPointerLock', { configurable: true, value: undefined })
    const requests = desktop(() => 'relative')
    const changed = vi.fn()
    look.begin({ changed, exit: vi.fn(), releaseKey: () => false })
    await hidden()
    expect(look.captured).toBe(true)
    const target = ['blur', 'pagehide'].includes(reason) ? window : canvas
    target.dispatchEvent(new Event(reason))
    expect(look.captured).toBe(false)
    expect(changed.mock.calls).toEqual([[true], [false]])
    expect(requests.at(-1)?.action).toBe('stop')
    expect(canvas.style.cursor).toBe('crosshair')
  },
)

test('a canceled grab cannot re-enter first person or release its replacement', async () => {
  let finish: ((motion: Motion) => void) | undefined
  const requests = desktop(() => (finish ? 'relative' : new Promise((resolve) => (finish = resolve))))
  const changed = vi.fn()
  look.begin({ changed, exit: vi.fn(), releaseKey: () => false })
  await vi.waitFor(() => expect(finish).toBeDefined())
  look.pause()
  look.capture()
  await hidden()
  finish!('relative')
  await new Promise(requestAnimationFrame)
  expect(requests.at(-1)).toEqual({ id: requests[0]!.id, action: 'stop' })
  expect(changed.mock.calls).toEqual([[true]])
  expect(look.captured).toBe(true)
  stop()
  expect(requests.at(-1)).toEqual({ id: requests[2]!.id, action: 'stop' })
  expect(look.captured).toBe(false)
})
