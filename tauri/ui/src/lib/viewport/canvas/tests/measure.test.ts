import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import type { FrameRequest } from '../../../../bindings/sb-render/presenter'
import { mockBackend } from '$lib/api/mock'
import { measure, middle, setups } from '../measure/measure'
import { write, type Report } from '../measure/report'
import { addedDelay, assess, production } from '../measure/gate'
import { FakeSocket, type Sample } from './samples'

/** Draws as Rust does: when the page can take a picture and something has moved. Each takes 5 ms. */
class Quick extends FakeSocket {
  #given = 0
  #allowed = 0
  #input = 0
  #changed = true
  #busy = false

  override send(text: string) {
    super.send(text)
    const { pictures, input, events } = JSON.parse(text) as FrameRequest
    if (pictures === undefined) return
    this.#allowed = pictures
    this.#input = input
    this.#changed ||= events.some((event) => event.kind === 'move')
    this.#draw()
  }

  #draw() {
    if (this.#busy || !this.#changed || this.#given >= this.#allowed) return
    this.#busy = true
    this.#changed = false
    const input = this.#input
    setTimeout(() => {
      this.#busy = false
      const isFinal = this.#given === 0
      this.give({
        number: ++this.#given,
        input,
        turn: input,
        width: 64,
        height: 36,
        isFinal,
        format: isFinal ? 'rgba' : 'planes',
      })
      this.#draw()
    }, 5)
  }
}

function changeReplies(change: (sample: Partial<Sample>) => Partial<Sample>) {
  vi.stubGlobal(
    'WebSocket',
    class extends Quick {
      override give(sample: Partial<Sample>) {
        super.give(change(sample))
      }
    },
  )
}

beforeEach(() => {
  FakeSocket.all = []
  FakeSocket.works = true
  vi.stubGlobal('WebSocket', Quick)
  mockBackend({ 'viewport/socket': () => ({ port: 1, token: 't' }), 'frame-speed/quality': () => null })
})

afterEach(() => {
  vi.useRealTimers()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

function useDisplayClock() {
  // A fake 5 ms draw can take hundreds of milliseconds under contention.
  // Keep both the draw and refresh on one clock to test the actual protocol.
  vi.useFakeTimers({
    toFake: ['setTimeout', 'clearTimeout', 'requestAnimationFrame', 'cancelAnimationFrame', 'performance'],
  })
}

test('pictures that come quickly are as many as the frames of the screen', async () => {
  useDisplayClock()
  const canvas = document.createElement('canvas')
  document.body.append(canvas)
  const setup = { ...setups[0]!, size: [64, 36] as [number, number] }
  const frames: number[] = []
  let counting = requestAnimationFrame(function count(now) {
    frames.push(now)
    counting = requestAnimationFrame(count)
  })
  const pending = measure(1, canvas, setup, { warmUp: 60, duration: 300 })
  await vi.advanceTimersByTimeAsync(700)
  const result = await pending
  cancelAnimationFrame(counting)
  canvas.remove()
  const refresh = 1000 / middle(frames.slice(1).map((time, i) => time - frames[i]!))
  // Half as many if a move of the mouse went with the picture before
  expect(result.fps).toBeGreaterThan(refresh * 0.7)
  expect(result.fps).toBeLessThan(refresh * 1.1)
  expect(result.latency).toBeGreaterThan(5)
  expect(result.latencySlow).toBeGreaterThanOrEqual(result.latency)
  expect(result.elapsed).toBeGreaterThanOrEqual(300)
  expect(result.inputs).toBeGreaterThan(0)
  expect(result.fps).toBeCloseTo((1000 * result.pictures) / result.elapsed)
  expect([result.draw, result.wait]).toEqual([1.5, 2.5])
})

test.for([
  ['scaled down', { width: 32, height: 18 }, 'resolution'],
  ['wrong format', { format: 'rgba' }, 'format'],
  ['duplicate number', { number: 1 }, 'sequence'],
  ['skipped number', { number: 3 }, 'sequence'],
  ['future input', { input: 999 }, 'sequence'],
  ['static camera', { turn: 0 }, 'moving view'],
  ['non-finite camera', { turn: NaN }, 'invalid view'],
  ['marked at rest', { isFinal: true, format: 'rgba' }, 'moving view'],
] as const)('an orbit cannot be verified with a bad moving picture (%s)', async ([, fault, reason]) => {
  useDisplayClock()
  changeReplies((sample) => (sample.number === 2 ? { ...sample, ...fault } : sample))
  const setup = { ...setups[0]!, size: [64, 36] as [number, number] }
  const pending = measure(1, document.createElement('canvas'), setup, { warmUp: 60, duration: 300 })
  const rejected = expect(pending).rejects.toThrow(reason)
  await vi.advanceTimersByTimeAsync(700)
  await rejected
  expect(FakeSocket.last.readyState).toBe(3)
})

test('an orbit cannot count a move twice after its input number goes backwards', async () => {
  useDisplayClock()
  changeReplies((sample) => (sample.number === 5 ? { ...sample, input: 0 } : sample))
  const setup = { ...setups[0]!, size: [64, 36] as [number, number] }
  const pending = measure(1, document.createElement('canvas'), setup, { warmUp: 60, duration: 300 })
  const rejected = expect(pending).rejects.toThrow('sequence')
  await vi.advanceTimersByTimeAsync(700)
  await rejected
})

test('full-size still pictures are valid between scaled turns and cannot inflate the moving rate', async () => {
  useDisplayClock()
  let shown = 0
  changeReplies((sample) => {
    if (sample.number! % 2) {
      return { ...sample, input: shown, turn: shown, isFinal: true, format: 'rgba' }
    }
    shown = sample.input!
    return { ...sample, width: 32, height: 18 }
  })
  const setup = { ...setups[0]!, scale: 0.5, size: [64, 36] as [number, number] }
  const pending = measure(1, document.createElement('canvas'), setup, { warmUp: 60, duration: 300 })
  await vi.advanceTimersByTimeAsync(700)
  const result = await pending
  expect(result.fps).toBeGreaterThan(20)
  expect(result.fps).toBeLessThan(40)
  expect(result.inputs).toBeGreaterThan(result.pictures)
})

test('a stream acknowledging no moves cannot supply orbit timings', async () => {
  useDisplayClock()
  changeReplies((sample) => ({ ...sample, input: 0, turn: 0, isFinal: true, format: 'rgba' }))
  const setup = { ...setups[0]!, size: [64, 36] as [number, number] }
  const pending = measure(1, document.createElement('canvas'), setup, { warmUp: 60, duration: 300 })
  const rejected = expect(pending).rejects.toThrow('No measured moves')
  await vi.advanceTimersByTimeAsync(700)
  await rejected
})

test('an interrupted stream does not count as a slow orbit', async () => {
  useDisplayClock()
  const canvas = document.createElement('canvas')
  const setup = { ...setups[0]!, size: [64, 36] as [number, number] }
  const pending = measure(1, canvas, setup, { warmUp: 20, duration: 300 })
  const broken = expect(pending).rejects.toThrow('The connection broke during the orbit')
  await vi.advanceTimersByTimeAsync(150)
  FakeSocket.last.end()
  await vi.advanceTimersByTimeAsync(50)
  await broken
})

test.each(['webgl2', '2d'] as const)('a lost %s drawing context invalidates the orbit', async (type) => {
  useDisplayClock()
  const canvas = document.createElement('canvas')
  const context = canvas.getContext(type)!
  expect(context).not.toBeNull()
  const setup = { ...setups[0]!, size: [64, 36] as [number, number] }
  const pending = measure(1, canvas, setup, { warmUp: 20, duration: 300 })
  const broken = expect(pending).rejects.toThrow('drawing context')
  await vi.advanceTimersByTimeAsync(150)
  if (context instanceof WebGL2RenderingContext) {
    context.getExtension('WEBGL_lose_context')!.loseContext()
  } else {
    // A context restored before the next display tick still broke this run.
    canvas.dispatchEvent(new Event('contextlost'))
    canvas.dispatchEvent(new Event('contextrestored'))
  }
  await vi.advanceTimersByTimeAsync(600)
  await broken
  expect(FakeSocket.last.readyState).toBe(3)
})

test('an unavailable canvas cannot supply a frame rate', async () => {
  useDisplayClock()
  const canvas = document.createElement('canvas')
  vi.spyOn(canvas, 'getContext').mockReturnValue(null)
  const setup = { ...setups[0]!, size: [64, 36] as [number, number] }
  const pending = measure(1, canvas, setup, { warmUp: 20, duration: 300 })
  const broken = expect(pending).rejects.toThrow('drawing context')
  await vi.advanceTimersByTimeAsync(750)
  await broken
  expect(FakeSocket.all).toHaveLength(0)
})

const report: Report = {
  refresh: 60,
  results: [],
  tables: [],
  strict: null,
  webview: true,
  wasHidden: false,
  lostFocus: false,
}
const speed = {
  latency: 20,
  latencySlow: 30,
  gap: 33,
  draw: 1,
  wait: 2,
  paint: 0.5,
  pictures: 179,
  inputs: 716,
  elapsed: 3003.36,
}
const opened = {
  viewport: 1,
  card: 'A card',
  features: ['X', 'Y'],
  objects: 4000,
  triangles: 4096000,
  version: 'abc',
  adapterType: 'DiscreteGpu',
  debugBuild: false,
}

test('there is something to send back whatever happens', () => {
  const early = write({ ...report, failure: 'No graphics card can draw the 3D view' })
  expect(early).toContain('It ended early: No graphics card can draw the 3D view')
  expect(early).toContain('Many textures in one draw: not tried')
  const text = write({
    ...report,
    opened,
    complete: true,
    wrongPixels: 0,
    baseline: 8,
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
  expect(lines).toContain('1080p, planes, 2 ahead 59.60 20.00 30.00 33.00 1.00 2.00 0.50 179 716 3003.36')
  expect(lines).toContain('1080p, planes, 1 ahead No picture came')
  expect(lines).toContain('1024 textures 0.12 1.00 12.35')
  expect(lines).toContain('4096 textures failed failed failed')
  expect(lines).toContain('1080p delivery pass')
  expect(lines).toContain('C# median delay 8.00 ms')
  expect(lines).toContain('Added delay 12.00 ms')
  expect(text).toContain('the browser asked for the permission')
  const mixed = [0, 5, null].map((wrongPixels) => write({ ...report, wrongPixels }).match(/one draw: (.*)\r/)?.[1])
  expect(mixed).toEqual(['right', 'WRONG in 5 pixels', 'could NOT be drawn'])
})

test('the median and p95 include the appropriate ranks for even samples', () => {
  expect(middle([3, 1, 2, 4])).toBe(2.5)
  expect(
    middle(
      Array.from({ length: 20 }, (_, i) => 20 - i),
      0.95,
    ),
  ).toBe(19)
})

const orbit = { ...speed, setup: setups[4]!, fps: 45, latency: 45, latencySlow: 51 }
const full: Report = { ...report, opened, complete: true, baseline: 10, wrongPixels: 0, results: [orbit] }

test('W13 requires the frame rate and added delay of the same full-size production path', () => {
  expect(assess(full).status).toBe('pass')
  expect(addedDelay(full, production(full))).toBe(35)
  const fast = { ...orbit, setup: setups[7]!, fps: 60, latency: 10 }
  for (const sample of [
    { ...orbit, fps: 44.999 },
    { ...orbit, latency: 45.001 },
  ]) {
    expect(assess({ ...full, results: [fast, sample] }).status).toBe('fail')
  }
  expect(assess({ ...full, results: [fast] }).status).toBe('unverified')
  expect(assess({ ...full, opened: { ...opened, adapterType: 'IntegratedGpu' } }).status).toBe('pass')
})

test('diagnostic, interrupted and unpaired samples cannot approve or reject the transport', () => {
  for (const change of [
    { complete: false },
    { quick: true },
    { wasHidden: true },
    { failure: 'lost adapter' },
    { refresh: 30 },
    { baseline: undefined },
    { baseline: NaN },
    { baseline: -1 },
    { wrongPixels: 1 },
    { wrongPixels: null },
    { opened: { ...opened, debugBuild: true } },
    { opened: { ...opened, objects: 100 } },
    { opened: { ...opened, triangles: 0 } },
    { opened: { ...opened, adapterType: 'Cpu' } },
    { opened: { ...opened, adapterType: 'VirtualGpu' } },
    { results: [{ setup: orbit.setup, error: 'The canvas lost its drawing context' }] },
    { results: [{ ...orbit, inputs: 0 }] },
    { results: [{ ...orbit, elapsed: 600 }] },
    { results: [{ ...orbit, setup: { ...orbit.setup, scale: 0.5 } }] },
    { results: [{ ...orbit, setup: { ...orbit.setup, commands: true } }] },
    { results: [{ ...orbit, setup: { ...orbit.setup, desynchronized: true } }] },
  ])
    expect(assess({ ...full, ...change }).status).toBe('unverified')
  expect(write({ ...full, baseline: undefined })).toContain('C# median delay   not supplied')
})

test.each([45, 38])('only the focused desktop webview can settle W13 at %i fps', (fps) => {
  const measured = { ...full, results: [{ ...orbit, fps }] }
  expect(assess(measured).status).toBe(fps >= 45 ? 'pass' : 'fail')
  const external = write({ ...measured, webview: false })
  expect(external).toContain('Window    external browser')
  expect(external).toContain('1080p delivery    unverified')
  expect(external).toContain('Repeat in the Frame Speed desktop program')
  const background = write({ ...measured, lostFocus: true })
  expect(background).toContain('Window    desktop webview')
  expect(background).toContain('1080p delivery    unverified')
  expect(background).toContain('Keep the window focused')
  expect(background).toContain(`Delivered         ${fps}.00 fps`)
})
