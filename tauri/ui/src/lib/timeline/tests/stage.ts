/** A timeline that is pressed, dragged and looked at as a user does it. */
import { onTestFinished, vi } from 'vitest'
import { cdp, page, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import type { Bar, Mark, TimelineProps } from '..'
import Stage from './Stage.svelte'

export const RED = 'rgb(200, 0, 0)'
export const GREEN = 'rgb(0, 160, 0)'
export const BLUE = 'rgb(40, 60, 220)'

/** Where the track begins, and how high the ruler and a row are. */
const LEFT = 106
const RULER = 24
const ROW = 20

const send = (name: string, params: object) =>
  (cdp() as unknown as { send(name: string, params: object): Promise<unknown> }).send(name, params)

export const bar = (
  id: string | number,
  row: number,
  start: number,
  end: number | null,
  more: Partial<Bar> = {},
): Bar => ({
  id,
  row,
  start,
  end,
  color: RED,
  edit: { move: true, start: true, end: true },
  ...more,
})
export const mark = (id: string | number, row: number, at: number, more: Partial<Mark> = {}): Mark => ({
  id,
  row,
  at,
  color: RED,
  ...more,
})
export const rows = (...ids: string[]) => ids.map((id) => ({ id, label: `Row ${id}` }))

type Keys = 'Shift' | 'Control' | 'Alt'
type At = [frame: number, row: number, more?: { x?: number; y?: number }]

/** Ten pixels a frame, a hundred frames. Row -1 is the ruler. */
export async function stage(props: Partial<TimelineProps<string>> = {}, onfield?: (text: string) => void) {
  await page.viewport(1300, 600)
  const first: TimelineProps<string> = {
    target: 'one',
    label: 'Timeline',
    rows: rows('a', 'b', 'c', 'd'),
    extent: { start: 0, end: 100 },
    seekable: { start: 0, end: 100 },
    gutter: 100 / 14,
    rowHeight: ROW / 14,
    ...props,
  }
  const { component, container, unmount } = await render(Stage, { first, onfield })
  const find = <T extends HTMLElement>(what: string) => container.querySelector<T>(what)!
  const scroller = find('.scroller')
  const bars = scroller.offsetWidth - scroller.clientWidth
  find('.stage').style.width = `${LEFT + 1000 + 6 + bars}px`
  await vi.waitFor(() => {
    if (find<HTMLCanvasElement>('.canvas canvas').width !== 1012) throw new Error('not measured')
  })

  const point = ([frame, row, { x = 0, y = 0 } = {}]: At) => ({
    x: LEFT + frame * 10 + x,
    y: (row < 0 ? RULER / 2 : RULER + (row + 0.5) * ROW) + y,
  })
  let last = { x: 0, y: 0 }
  let buttons = 0
  const down = new Set<Keys>()
  // A Control-click opens a context menu on macOS. Match the modifier
  // passed through the real keyboard and the injected pointer events.
  const mac = navigator.platform.startsWith('Mac')
  const primary = mac ? 4 : 2
  const physicalKey = (key: Keys) => (mac && key === 'Control' ? 'Meta' : key)
  const mouse = (type: string, more: object = {}) =>
    send('Input.dispatchMouseEvent', {
      type,
      ...last,
      buttons,
      modifiers: (down.has('Alt') ? 1 : 0) + (down.has('Control') ? primary : 0) + (down.has('Shift') ? 8 : 0),
      ...more,
    })
  const bits = { left: 1, right: 2, middle: 4 }

  const user = {
    /** The pointer to a frame and a row, with pixels beside it. */
    async move(...at: At) {
      last = point(at)
      // As from a real one: without its button the browser takes the pointer away from the frame
      const button = (Object.keys(bits) as (keyof typeof bits)[]).find((button) => buttons & bits[button])
      await mouse('mouseMoved', { button: button ?? 'none' })
    },
    async press(button: keyof typeof bits = 'left') {
      buttons |= bits[button]
      await mouse('mousePressed', { button, clickCount: 1 })
    },
    async release(button: keyof typeof bits = 'left') {
      buttons &= ~bits[button]
      await mouse('mouseReleased', { button, clickCount: 1 })
    },
    async click(...at: At) {
      await user.move(...at)
      await user.press()
      await user.release()
    },
    /** From the first place through all others, and let go. */
    async drag(...path: At[]) {
      await user.take(...path)
      await user.release()
    },
    async take(...path: At[]) {
      await user.move(...path[0]!)
      await user.press()
      for (const at of path.slice(1)) await user.move(...at)
    },
    async hold(key: Keys) {
      down.add(key)
      await userEvent.keyboard(`{${physicalKey(key)}>}`)
    },
    async letGo(key: Keys) {
      down.delete(key)
      await userEvent.keyboard(`{/${physicalKey(key)}}`)
    },
    wheel: (deltaY: number, deltaX = 0) => mouse('mouseWheel', { deltaX, deltaY }),
    /** Keys as in `userEvent.keyboard`. */
    keys: (keys: string) => userEvent.keyboard(keys),
  }
  onTestFinished(async () => {
    for (const key of [...down]) await user.letGo(key)
    for (const button of ['left', 'right', 'middle'] as const) if (buttons & bits[button]) await user.release(button)
  })

  const canvas = find<HTMLCanvasElement>('.scroller').parentElement!.querySelector('canvas')!
  const pixels = (x: number, y: number, width: number) => canvas.getContext('2d')!.getImageData(x, y, width, 1).data

  /** In the middle of a row, `x` pixels after the start. */
  function colorAt(x: number, row: number): string {
    const [r, g, b] = pixels(6 + x, (row + 0.5) * ROW, 1)
    return `rgb(${r}, ${g}, ${b})`
  }

  /** The frames from where to where this colour is in a row, in whole ones. */
  function drawn(color: string, row = 0): [start: number, end: number][] {
    const { width } = canvas
    const data = pixels(0, (row + 0.5) * ROW, width)
    const [r, g, b] = color.match(/\d+/g)!.map(Number)
    const found: [number, number][] = []
    for (let x = 0; x < width; x++) {
      const at = x * 4
      if (data[at] !== r || data[at + 1] !== g || data[at + 2] !== b) continue
      const before = found.at(-1)
      // Lines and points may be between
      if (before && x - before[1] < 4) before[1] = x
      else found.push([x, x])
    }
    return found.map(([from, to]) => [Math.round((from - 6) / 10), Math.round((to - 6) / 10)])
  }

  return {
    ...component,
    set: component.set as (more: Partial<TimelineProps<string>>) => void,
    unmount,
    user,
    colorAt,
    drawn,
    find,
    scroller,
    root: find('.timeline'),
    /** Which frame an element over the canvas is at. */
    frameOf: (what: string) => (Number(/translateX\((.*)px\)/.exec(find(what).style.transform)![1]) - 6) / 10,
  }
}

/** For what the browser does by itself. */
export const soon = (ms = 40) => new Promise((resolve) => setTimeout(resolve, ms))

export function promised<T = void>() {
  let resolve!: (value: T) => void
  let reject!: (reason: unknown) => void
  const promise = new Promise<T>((yes, no) => ([resolve, reject] = [yes, no]))
  return { promise, resolve, reject }
}
export const refused = () => new ApiError({ code: 'Invalid', message: 'refused', details: null })

/** Failures that nothing in the timeline shows. */
export function unhandled() {
  const seen = vi.fn()
  const see = (event: PromiseRejectionEvent) => {
    event.preventDefault()
    event.stopImmediatePropagation()
    seen(ApiError.from(event.reason).message)
  }
  addEventListener('unhandledrejection', see, true)
  onTestFinished(() => removeEventListener('unhandledrejection', see, true))
  return seen
}

/** The keys that get as far as the shell, which listens at the window. */
export function shell() {
  const seen: string[] = []
  const see = (event: KeyboardEvent) => void (event.defaultPrevented || seen.push(event.key))
  addEventListener('keydown', see)
  onTestFinished(() => removeEventListener('keydown', see))
  return seen
}

/** Only timers that a test lets run. */
export function stopClock() {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
  onTestFinished(() => {
    // Such as those that take a listener away again
    vi.runOnlyPendingTimers()
    vi.useRealTimers()
  })
}
