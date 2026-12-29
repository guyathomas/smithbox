import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import type { PictureInfo } from '../picture'
import { ViewportCanvas } from '..'
import Parent from './Parent.svelte'
import { FakeSocket, type Color } from './samples'

const events = () => FakeSocket.last.requests.flatMap((request) => request.events)
const sizes = () => FakeSocket.last.requests.map((request) => request.size)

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

async function show(
  props: {
    onpicture?: (picture: PictureInfo) => void
    onended?: () => void
    onvisibility?: (visible: boolean) => void
  } = {},
) {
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

const pause = (time: number) => new Promise((resolve) => setTimeout(resolve, time))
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
  expect(FakeSocket.last.onopen).toBeNull()
  expect(FakeSocket.last.onmessage).toBeNull()
  expect(FakeSocket.last.onclose).toBeNull()
})

test('it hands on what the user does', async () => {
  const { canvas } = await show()
  await userEvent.click(canvas, { position: { x: 30, y: 40 } })
  await vi.waitFor(() => expect(events().map((event) => event.kind)).toContain('up'))
  const down = events().find((event) => event.kind === 'down')
  expect(down).toMatchObject({ button: 0, at: [30, 40] })
  expect(document.activeElement).toBe(canvas)
})

test('nothing is drawn while nobody can see it', async () => {
  const { target, canvas } = await show()
  FakeSocket.last.give(plain([200, 100, 50]))
  // Another tab of a dock hides it like this, and it keeps its size
  target.style.visibility = 'hidden'
  FakeSocket.last.give({ ...plain([200, 100, 50]), number: 2 })
  await vi.waitFor(() => expect(sizes().at(-1)).toEqual([0, 0]))
  const count = sizes().length
  await pause(100)
  expect(sizes().length - count).toBeLessThan(3)
  target.style.visibility = ''
  await vi.waitFor(() => expect(sizes().at(-1)).toEqual([200, 100]))

  // Out of the page, with a picture on its way
  target.style.display = 'none'
  await vi.waitFor(() => expect(sizes().at(-1)).toEqual([0, 0]))
  FakeSocket.last.give({ ...plain([50, 100, 200]), number: 3 })
  expect([canvas.width, canvas.height]).toEqual([200, 100])
  target.style.display = ''
  await vi.waitFor(() => expect(sizes().at(-1)).toEqual([200, 100]))
})

test('media owners can follow hidden dock and browser tabs without another picture', async () => {
  const states: boolean[] = []
  const { target, screen } = await show({ onvisibility: (visible) => states.push(visible) })
  expect(states).toEqual([true])
  target.style.visibility = 'hidden'
  await vi.waitFor(() => expect(states).toEqual([true, false]))
  target.style.visibility = ''
  await vi.waitFor(() => expect(states.at(-1)).toBe(true))
  const background = vi.spyOn(document, 'hidden', 'get').mockReturnValue(true)
  document.dispatchEvent(new Event('visibilitychange'))
  expect(states.at(-1)).toBe(false)
  background.mockReturnValue(false)
  document.dispatchEvent(new Event('visibilitychange'))
  await vi.waitFor(() => expect(states.at(-1)).toBe(true))
  await screen.unmount()
  expect(states).toEqual([true, false, true, false, true, false])
})

test('the last picture stays until there is one of the new size', async () => {
  const { target, canvas } = await show()
  FakeSocket.last.give(plain([200, 100, 50]))
  let seen: number[] = []
  const observer = new ResizeObserver(() => (seen = [canvas.width, ...middle(canvas)]))
  target.style.width = '180px'
  // Called after the component's own
  observer.observe(canvas)
  await vi.waitFor(() => expect(seen).toEqual([180, 200, 100, 50]))
  observer.disconnect()
})

test('the canvas stays when its parent changes something else', async () => {
  const screen = await render(Parent, { info: { viewport: 1, title: 'one' } })
  const canvas = screen.container.querySelector('canvas')
  await vi.waitFor(() => expect(FakeSocket.last?.requests.length).toBeGreaterThan(0))
  await screen.rerender({ info: { viewport: 1, title: 'two' } })
  await expect.element(screen.getByText('two')).toBeInTheDocument()
  await pause(50)
  expect(screen.container.querySelector('canvas')).toBe(canvas)
  expect(FakeSocket.all.length).toBe(1)
  await screen.rerender({ info: { viewport: 2, title: 'two' } })
  await vi.waitFor(() => expect(FakeSocket.last.sent[0]).toMatchObject({ viewport: 2 }))
  expect(FakeSocket.all.length).toBe(2)
  expect(FakeSocket.all[0]!.readyState).toBe(3)
})

test('viewports that were closed take nothing from one that is open', async () => {
  const { canvas } = await show()
  FakeSocket.last.give(plain([200, 100, 50]))
  const lost = vi.fn()
  canvas.addEventListener('webglcontextlost', lost)
  // A browser allows 16
  for (let i = 0; i < 20; i++) {
    const { screen } = await show()
    FakeSocket.last.give(plain([1, 2, 3]))
    await screen.unmount()
  }
  await pause(100)
  expect(lost).not.toHaveBeenCalled()
})

test('closing a viewport redraws the surviving picture once from its own textures', async () => {
  const onpicture = vi.fn()
  const { canvas } = await show({ onpicture })
  const first = FakeSocket.last
  first.give(plain([200, 100, 50]))
  const other = await show()
  FakeSocket.last.give(plain([1, 2, 3]))

  const gl = canvas.getContext('webgl2')!
  const upload = vi.spyOn(gl, 'texSubImage2D')
  const draw = gl.drawArrays.bind(gl)
  const seen: number[][] = []
  vi.spyOn(gl, 'drawArrays').mockImplementation((mode, start, count) => {
    draw(mode, start, count)
    // The drawing buffer can be discarded after presentation.
    seen.push(middle(canvas))
  })
  await other.screen.unmount()
  await pause(100)
  expect(seen).toEqual([[200, 100, 50]])
  expect(upload).not.toHaveBeenCalled()
  expect(onpicture).toHaveBeenCalledOnce()
  expect(first.readyState).toBe(FakeSocket.OPEN)
})

test('a sibling closing leaves hidden, empty and lost contexts alone', async () => {
  const hidden = await show()
  FakeSocket.last.give(plain([200, 100, 50]))
  hidden.target.style.visibility = 'hidden'
  const empty = await show()
  const lost = await show()
  FakeSocket.last.give(plain([1, 2, 3]))
  const other = await show()

  const card = lost.canvas.getContext('webgl2')!
  card.getExtension('WEBGL_lose_context')!.loseContext()
  await vi.waitFor(() => expect(card.isContextLost()).toBe(true))
  const draws = [hidden, empty, lost].map(({ canvas }) => vi.spyOn(canvas.getContext('webgl2')!, 'drawArrays'))
  await other.screen.unmount()
  for (const draw of draws) expect(draw).not.toHaveBeenCalled()
})

test('where the browser does not tell the exact size, the scale of the screen is watched', async () => {
  // As WebKit
  const observe = ResizeObserver.prototype.observe
  vi.spyOn(ResizeObserver.prototype, 'observe').mockImplementation(function (this: ResizeObserver, target, options) {
    if (options?.box === 'device-pixel-content-box') throw new TypeError('unknown')
    observe.call(this, target, options)
  })
  const scale = new EventTarget()
  vi.spyOn(window, 'matchMedia').mockReturnValue(scale as MediaQueryList)
  await show()
  vi.stubGlobal('devicePixelRatio', 2)
  scale.dispatchEvent(new Event('change'))
  await vi.waitFor(() => expect(sizes().at(-1)).toEqual([400, 200]))
})

test('it says when there is nothing more to come', async () => {
  vi.spyOn(console, 'warn').mockImplementation(() => {})
  const onended = vi.fn()
  await show({ onended })
  mockBackend({})
  FakeSocket.last.end()
  await vi.waitFor(() => expect(onended).toHaveBeenCalledOnce(), { timeout: 5000 })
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
