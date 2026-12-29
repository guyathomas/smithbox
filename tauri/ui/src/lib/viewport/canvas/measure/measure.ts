import type { ViewportId } from '../../../../bindings/sb-render/presenter'
import { callApp } from '$lib/api'
import { ViewportClient } from '../client'
import { createPainter } from '../painter'
import type { Picture } from '../picture'

export interface Setup {
  name: string
  size: [number, number]
  planes: boolean
  /** Of the pictures' width and height */
  scale?: number
  ahead: number
  commands?: boolean
  desynchronized?: boolean
}

/** Times are in milliseconds. */
export interface Result {
  setup: Setup
  /** Actual sample sizes, excluding warmup. */
  elapsed: number
  pictures: number
  inputs: number
  /** Frames of the screen with a new view of the orbit, per second. */
  fps: number
  /** From a move entering the client to submission of its first canvas paint. */
  latency: number
  /** 19 of 20 are faster. */
  latencySlow: number
  /** The longest time without a new picture. */
  gap: number
  /** Recording the drawing, then the graphics card, then painting it on the page. */
  draw: number
  wait: number
  paint: number
}

const sizes: [string, [number, number]][] = [
  ['720p', [1280, 720]],
  ['1080p', [1920, 1080]],
  ['1440p', [2560, 1440]],
]

export const setups: Setup[] = [
  ...sizes.flatMap(([name, size]) =>
    [true, false].flatMap((planes) => [2, 1].map((ahead) => ({ name, size, planes, ahead }))),
  ),
  { name: '1080p, straight to the screen', size: [1920, 1080], planes: true, ahead: 2, desynchronized: true },
  { name: '1080p, without the socket', size: [1920, 1080], planes: true, ahead: 2, commands: true },
  { name: '2160p at half size', size: [3840, 2160], planes: true, scale: 0.5, ahead: 2 },
]

/** In a frame of the screen. */
const MOVES = 4

const frame = () => new Promise<number>(requestAnimationFrame)
const pause = (time: number) => new Promise((resolve) => setTimeout(resolve, time))

/** Median, or the nearest-rank percentile when a different fraction is specified. */
export function middle(numbers: number[], part = 0.5): number {
  const sorted = [...numbers].sort((a, b) => a - b)
  const count = sorted.length
  if (!count) return NaN
  if (part === 0.5 && count % 2 === 0) return (sorted[count / 2 - 1]! + sorted[count / 2]!) / 2
  return sorted[Math.max(0, Math.min(Math.ceil(count * part) - 1, count - 1))]!
}

/** Frames of the screen per second. */
export async function refreshRate(): Promise<number> {
  const times: number[] = []
  for (let i = 0; i < 60; i++) times.push(await frame())
  return 1000 / middle(times.slice(1).map((time, i) => time - times[i]!))
}

/** The presenter can send a full RGBA picture at rest, even in a scaled
 * planes run. Only new turns of the orbit count toward the moving rate. */
function checkPicture(picture: Picture, last: Picture | undefined, setup: Setup, moved: boolean) {
  const { width, height, isFinal, view } = picture
  const scale = isFinal ? 1 : (setup.scale ?? 1)
  const [w, h] = setup.size
  if (width !== Math.round(w * scale) || height !== Math.round(h * scale))
    return 'The picture size did not match the requested resolution'
  if (picture.format !== (!isFinal && setup.planes ? 'planes' : 'rgba'))
    return 'The picture format did not match the requested delivery path'
  if (!view.every(Number.isFinite)) return 'The camera supplied an invalid view'
  if (moved && (isFinal || !last || view.every((value, index) => value === last.view[index])))
    return 'A move was acknowledged without a new moving view'
}

/** Turns the camera for a while, as a user does who drags. */
export async function measure(
  viewport: ViewportId,
  canvas: HTMLCanvasElement,
  setup: Setup,
  { warmUp = 700, duration = 3000 } = {},
): Promise<Result> {
  const { size, planes, scale = 1, ahead, commands, desynchronized } = setup
  await callApp('frame-speed/quality', { viewport, planes, scale })
  const painter = createPainter(canvas, { desynchronized })
  if (!painter.available()) {
    painter.close()
    throw new Error('No drawing context is available for the canvas')
  }
  // Even a context restored before the next display tick interrupted the orbit.
  let lost = false
  const lostContext = () => (lost = true)
  canvas.addEventListener('webglcontextlost', lostContext)
  canvas.addEventListener('contextlost', lostContext)
  // Socket callbacks run outside the measurement promise. Surface any bad
  // sample on its next tick, even if good pictures arrived in the meantime.
  let invalid: string | undefined
  function checkOrbit() {
    if (invalid) throw new Error(invalid)
    if (lost || !painter.available()) throw new Error('The canvas lost its drawing context during the orbit')
  }
  /** Input numbers start at 1. Only moves have a time to measure. */
  const happened: (number | undefined)[] = [undefined]
  let last: Picture | undefined
  let isMeasured = false
  let firstMeasuredInput = Infinity
  let isNew = false
  const [latencies, draws, waits]: [number[], number[], number[]] = [[], [], []]

  const client = new ViewportClient({
    viewport,
    ahead,
    only: commands ? 'commands' : 'socket',
    paint(picture) {
      if (invalid) return
      const shown = last?.input ?? 0
      const covered = picture.input
      if (picture.number !== (last?.number ?? 0) + 1 || covered < shown || covered >= happened.length) {
        invalid = 'The picture or input acknowledgements arrived out of sequence'
        return
      }
      const moved = covered > shown && happened[covered] !== undefined
      invalid = checkPicture(picture, last, setup, moved)
      if (invalid) return
      painter.paint(picture, size)
      const now = performance.now()
      if (isMeasured && moved) {
        // Include all the moves coalesced into this frame, except the ones
        // made during warmup. Each move is counted once, on its first paint.
        for (let input = Math.max(shown + 1, firstMeasuredInput); input <= covered; input++) {
          const time = happened[input]
          if (time !== undefined && time <= now) latencies.push(now - time)
        }
        draws.push(picture.drawTime)
        waits.push(picture.waitTime)
        isNew = true
      }
      last = picture
    },
  })
  const modifiers = { ctrl: false, shift: false, alt: false }
  const at: [number, number] = [0, 0]
  const act = (event: Parameters<typeof client.add>[0]) => {
    const now = event.kind === 'move' ? performance.now() : undefined
    happened[client.add(event)] = now
  }
  let moving = true

  try {
    client.resize(...size)
    const started = performance.now()
    while (!last) {
      checkOrbit()
      if (performance.now() - started > 15_000) throw new Error('No picture came')
      await pause(20)
    }
    act({ kind: 'down', button: 0, at, modifiers })
    const begin = (await frame()) + warmUp
    let [before, previous, first] = [begin - warmUp, 0, 0]
    const shownAt: number[] = []
    for (;;) {
      const now = await frame()
      checkOrbit()
      if (client.interrupted) throw new Error('The connection broke during the orbit')
      if (isNew && isMeasured) shownAt.push(now)
      isNew = false
      if (now >= begin && !isMeasured) {
        isMeasured = true
        firstMeasuredInput = happened.length
        first = now
      }
      if (isMeasured && now - first >= duration) {
        previous = now
        break
      }
      // A mouse moves several times between two frames of the screen. With one move, a picture that comes quickly would
      // take it along, and there would be nothing to draw for the next frame
      const y = Math.sin(now / 300) * 3
      for (let i = 0; i < MOVES; i++) {
        const later = ((i + Math.random()) / MOVES) * (now - before) * 0.9
        setTimeout(() => moving && act({ kind: 'move', at, by: [5 / MOVES, y / MOVES], modifiers }), later)
      }
      before = now
    }
    isMeasured = false
    moving = false
    act({ kind: 'up', button: 0, at, modifiers })
    if (!latencies.length) throw new Error('No measured moves reached the canvas during the orbit')

    const paints: number[] = []
    for (let i = 0; i < 12; i++) {
      await frame()
      const start = performance.now()
      painter.paint(last, size)
      painter.finish()
      paints.push(performance.now() - start)
      checkOrbit()
    }
    const marks = [first, ...shownAt, previous]
    return {
      setup,
      elapsed: previous - first,
      pictures: shownAt.length,
      inputs: latencies.length,
      fps: (shownAt.length * 1000) / (previous - first),
      latency: middle(latencies),
      latencySlow: middle(latencies, 0.95),
      gap: Math.max(...marks.slice(1).map((time, i) => time - marks[i]!)),
      draw: middle(draws),
      wait: middle(waits),
      paint: middle(paints),
    }
  } finally {
    moving = false
    canvas.removeEventListener('webglcontextlost', lostContext)
    canvas.removeEventListener('contextlost', lostContext)
    client.close()
    painter.close()
  }
}
