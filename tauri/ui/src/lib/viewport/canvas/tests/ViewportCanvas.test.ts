import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { InputEvent } from '../../../../bindings/sb-render/presenter'
import { mockBackend } from '$lib/api/mock'
import type { PictureInfo } from '../picture'
import { ViewportCanvas } from '..'
import { FakeSocket, type Color } from './samples'

const none = { ctrl: false, shift: false, alt: false }
const events = () => FakeSocket.last.requests.flatMap((request) => request.events)
const kinds = () => events().map((event) => event.kind)

beforeEach(() => {
  FakeSocket.all = []
  FakeSocket.works = true
  vi.stubGlobal('WebSocket', FakeSocket)
  mockBackend({ 'viewport/socket': () => ({ port: 1, token: 't' }) })
})

afterEach(() => {
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

async function show(props: { onpicture?: (picture: PictureInfo) => void; lock?: number[] } = {}) {
  const target = document.createElement('div')
  target.style.cssText = 'position: fixed; left: 10px; top: 20px; width: 200px; height: 100px'
  document.body.append(target)
  const screen = await render(ViewportCanvas, { target, props: { viewport: 1, ...props } })
  await vi.waitFor(() => expect(FakeSocket.last?.requests.at(-1)?.size).toEqual([200, 100]))
  return { target, screen, canvas: target.querySelector('canvas')! }
}

function middle(canvas: HTMLCanvasElement): number[] {
  const copy = document.createElement('canvas')
  copy.width = copy.height = 1
  const context = copy.getContext('2d')!
  context.drawImage(canvas, 100, 50, 1, 1, 0, 0, 1, 1)
  return [...context.getImageData(0, 0, 1, 1).data.slice(0, 3)]
}

const plain = (color: Color) => ({ width: 200, height: 100, color: () => color })

test('it shows the pictures and follows its size', async () => {
  const seen: PictureInfo[] = []
  const { target, canvas, screen } = await show({ onpicture: (picture) => seen.push(picture) })
  FakeSocket.last.give(plain([200, 100, 50]))
  expect(middle(canvas)).toEqual([200, 100, 50])
  expect(seen.map((picture) => picture.width)).toEqual([200])
  target.style.width = '150px'
  await vi.waitFor(() => expect(FakeSocket.last.requests.at(-1)!.size).toEqual([150, 100]))
  await screen.unmount()
  expect(FakeSocket.last.readyState).toBe(3)
})

test('it hands on what the user does', async () => {
  const { canvas } = await show()
  await userEvent.click(canvas, { position: { x: 30, y: 40 }, button: 'right' })
  await vi.waitFor(() => expect(kinds()).toContain('up'))
  const down = events().find((event) => event.kind === 'down')
  expect(down).toEqual({ kind: 'down', button: 2, at: [30, 40], modifiers: none })
  expect(document.activeElement).toBe(canvas)

  await userEvent.keyboard('{Shift>}w{/Shift}')
  await vi.waitFor(() => expect(kinds().filter((kind) => kind === 'keyUp').length).toBe(2))
  const keys = events().filter((event) => event.kind === 'keyDown' || event.kind === 'keyUp')
  expect(keys.map((event) => (event as { code: string }).code)).toEqual(['ShiftLeft', 'KeyW', 'KeyW', 'ShiftLeft'])

  const scroll = new WheelEvent('wheel', { deltaY: -200, clientX: 20, clientY: 30, cancelable: true, ctrlKey: true })
  canvas.dispatchEvent(scroll)
  expect(scroll.defaultPrevented).toBe(true)
  canvas.blur()
  await vi.waitFor(() => expect(kinds().at(-1)).toBe('blur'))
  const wheel = events().find((event) => event.kind === 'wheel')
  expect(wheel).toEqual({ kind: 'wheel', steps: 2, at: [10, 10], modifiers: { ...none, ctrl: true } })
})

test('buttons that overlap, and moves', async () => {
  const { canvas } = await show()
  const send = (type: string, button: number, x: number, y: number) =>
    canvas.dispatchEvent(new PointerEvent(type, { button, clientX: x, clientY: y, pointerId: 1 }))
  vi.spyOn(canvas, 'setPointerCapture').mockImplementation(() => {})
  send('pointermove', -1, 15, 25)
  send('pointerdown', 0, 15, 25)
  // The browser sends these as moves
  send('pointermove', 2, 16, 25)
  send('pointermove', -1, 20, 35)
  send('pointermove', 2, 20, 35)
  send('pointerup', 0, 21, 35)
  send('pointerleave', -1, 0, 0)
  send('pointermove', -1, 50, 50)
  await vi.waitFor(() => expect(events().length).toBe(8))
  const short = events().map((event: InputEvent) => {
    if (event.kind === 'move') return ['move', ...event.at, ...event.by]
    return 'button' in event ? [event.kind, event.button] : [event.kind]
  })
  expect(short).toEqual([
    ['move', 5, 5, 0, 0],
    ['down', 0],
    ['down', 2],
    ['move', 10, 15, 5, 10],
    ['up', 2],
    ['up', 0],
    ['leave'],
    ['move', 40, 30, 0, 0],
  ])
})

test('a graphics card that is lost comes back, or the picture is painted without it', async () => {
  const { target, canvas } = await show()
  const card = canvas.getContext('webgl2')!.getExtension('WEBGL_lose_context')!
  FakeSocket.last.give(plain([10, 200, 30]))
  card.loseContext()
  await vi.waitFor(() => expect(canvas.getContext('webgl2')!.isContextLost()).toBe(true))
  await new Promise((resolve) => setTimeout(resolve, 50))
  // It can only be read until the browser has shown it
  let painted: number[] = []
  canvas.addEventListener('webglcontextrestored', () => (painted = middle(canvas)))
  card.restoreContext()
  await vi.waitFor(() => expect(painted).toEqual([10, 200, 30]))

  card.loseContext()
  const connections = FakeSocket.all.length
  await vi.waitFor(() => expect(target.querySelector('canvas')).not.toBe(canvas), { timeout: 4000 })
  await vi.waitFor(() => expect(FakeSocket.all.length).toBe(connections + 1))
  await vi.waitFor(() => expect(FakeSocket.last.requests.at(-1)?.size).toEqual([200, 100]))
  FakeSocket.last.give(plain([40, 50, 60]))
  expect(middle(target.querySelector('canvas')!)).toEqual([40, 50, 60])
})
