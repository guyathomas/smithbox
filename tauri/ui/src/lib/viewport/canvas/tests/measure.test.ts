import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import type { FrameRequest } from '../../../../bindings/sb-render/presenter'
import { mockBackend } from '$lib/api/mock'
import { measure, setups } from '../measure/measure'
import { isFastEnough, write, type Report } from '../measure/report'
import { FakeSocket } from './samples'

/** Draws as Rust does: when the page can take a picture and something has moved. Each takes 5 ms. */
class Quick extends FakeSocket {
  dragStart = NaN
  #given = 0
  #allowed = 0
  #input = 0
  #changed = true
  #busy = false

  override send(text: string) {
    super.send(text)
    const { pictures, input, events } = JSON.parse(text) as FrameRequest
    if (pictures === undefined) return
    // The down event is sent in the frame that starts the warm-up.
    if (events.some((event) => event.kind === 'down')) this.dragStart = Number(document.timeline.currentTime)
    this.#allowed = pictures
    this.#input = input
    this.#changed ||= events.length > 0
    this.#draw()
  }

  #draw() {
    if (this.#busy || !this.#changed || this.#given >= this.#allowed) return
    this.#busy = true
    this.#changed = false
    const input = this.#input
    setTimeout(() => {
      this.#busy = false
      this.give({ number: ++this.#given, input, width: 64, height: 36 })
      this.#draw()
    }, 5)
  }
}

beforeEach(() => {
  FakeSocket.all = []
  FakeSocket.works = true
  vi.stubGlobal('WebSocket', Quick)
  mockBackend({ 'viewport/socket': () => ({ port: 1, token: 't' }), 'frame-speed/quality': () => null })
})

afterEach(() => vi.unstubAllGlobals())

test('pictures that come quickly are as many as the frames of the screen', async () => {
  const canvas = document.createElement('canvas')
  document.body.append(canvas)
  const setup = { ...setups[0]!, size: [64, 36] as [number, number] }
  // Counted at the same time: beside other tests the browser shows fewer
  const frames: number[] = []
  let counting = requestAnimationFrame(function count(now) {
    frames.push(now)
    counting = requestAnimationFrame(count)
  })
  const timing = { warmUp: 200, duration: 1500 }
  const result = await measure(1, canvas, setup, timing).finally(() => {
    cancelAnimationFrame(counting)
    canvas.remove()
  })
  // Count the frames the browser actually delivered over the same interval.
  // A median interval of 16.7 ms can hide many missed frames on a busy runner.
  const begin = (FakeSocket.last as Quick).dragStart + timing.warmUp
  const first = frames.findIndex((time) => time >= begin)
  expect(first).toBeGreaterThanOrEqual(0)
  const last = frames.findIndex((time) => time - frames[first]! >= timing.duration)
  expect(last).toBeGreaterThan(first)
  const refresh = ((last - first) * 1000) / (frames[last]! - frames[first]!)
  // Half as many if a move of the mouse went with the picture before
  expect(result.fps).toBeGreaterThan(refresh * 0.7)
  expect(result.fps).toBeLessThan(refresh * 1.1)
  expect(result.latency).toBeGreaterThan(5)
  expect(result.latencySlow).toBeGreaterThanOrEqual(result.latency)
  expect([result.draw, result.wait]).toEqual([1.5, 2.5])
})

const report: Report = { refresh: 60, results: [], tables: [], strict: null, wasHidden: false }
const speed = { latency: 20, latencySlow: 30, gap: 33, draw: 1, wait: 2, paint: 0.5 }

test('there is something to send back whatever happens', () => {
  const early = write({ ...report, failure: 'No graphics card can draw the 3D view' })
  expect(early).toContain('It ended early: No graphics card can draw the 3D view')
  expect(early).toContain('Many textures in one draw: not tried')
  const text = write({
    ...report,
    opened: { viewport: 1, card: 'A card', features: ['X', 'Y'], objects: 4, triangles: 4096, version: 'abc' },
    results: [
      { setup: setups[4]!, fps: 59.6, ...speed },
      { setup: setups[5]!, error: 'No picture came' },
    ],
    tables: [
      { textures: 1024, make: 0.123, onePass: 1, eightPasses: 12.345 },
      { textures: 4096, make: null, onePass: null, eightPasses: null },
    ],
    strict: 'works after 5 ms, the browser asked for the permission',
  })
  const lines = text.split('\r\n').map((line) => line.replace(/ +/g, ' ').trim())
  expect(lines).toContain('Card A card')
  expect(lines).toContain('1080p, planes, 2 ahead 60 20 30 33 1.0 2.0 0.5')
  expect(lines).toContain('1080p, planes, 1 ahead No picture came')
  expect(lines).toContain('1024 textures 0.12 1.00 12.35')
  expect(lines).toContain('4096 textures failed failed failed')
  expect(lines).toContain('Fast enough (45 fps at 1080p): yes')
  expect(text).toContain('the browser asked for the permission')
  const mixed = [0, 5, null].map((wrongPixels) => write({ ...report, wrongPixels }).match(/one draw: (.*)\r/)?.[1])
  expect(mixed).toEqual(['right', 'WRONG in 5 pixels', 'could NOT be drawn'])
})

test('45 pictures a second at 1080p are enough', () => {
  const at = (index: number, fps: number, refresh = 60) =>
    isFastEnough({ ...report, refresh, results: [{ setup: setups[index]!, fps, ...speed }] })
  expect([at(4, 44), at(4, 45), at(7, 45)]).toEqual([false, true, true])
  // Another size says nothing about it, and a slow screen can't show more
  expect([at(0, 60), at(4, 28, 30)]).toEqual([false, true])
})
