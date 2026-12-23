/**
 * What the pointer and the arrow keys do, without a page. Each function takes the gesture as it is and gives the next one,
 * with what has to be told to the editor. While there is a gesture nothing else acts.
 */
import { clamp, roundEven, scaleFactor, type Axis, type Span } from './axis'
import { THRESHOLD } from './sizes'
import type { Drag, Dragged, Hit, ItemId, Modifiers, Picked, Pin, Row, TimelineProps } from './types'

/** `x` from the start of the track, `y` from the top of the first row, in pixels. */
export interface Point {
  x: number
  y: number
}

/** What a gesture is measured by. Asked anew each time, because the view may move during a drag. */
export interface Scene {
  axis: Axis
  seekable: Span
  playhead: number | undefined
  rows: readonly Row[]
  /** The height of a row. */
  line: number
  pins: readonly Pin[]
  snapSeek: boolean
  boxBy: 'touch' | 'centre'
  /** Only one item at a time can be selected. */
  single: boolean
  gesture: TimelineProps<unknown>['gesture']
  limit: ((drag: Drag) => Drag) | undefined
  /** What the editor listens for. */
  can: { pick: boolean; edit: boolean; seek: boolean; range: boolean; pin: boolean }
}

/** Kept in time and rows, so that it stays on what it was drawn around when the view moves. */
export interface Box {
  span: Span
  top: number
  bottom: number
}

interface Held {
  hit: Hit
  from: Point
  /** The time where it was pressed. */
  grab: number
  /** As they were last seen. The release doesn't ask again: what is shown is what happens. */
  keys: Modifiers
  /** The playhead at the press. While it plays, it goes on. */
  pivot: number | undefined
}

export type Gesture =
  /** Not moved far enough to be a drag. `empty`: beside the bars and marks. */
  | ({
      kind: 'press'
      next?: 'items' | 'box' | 'range' | 'pin'
      collapse?: ItemId
      click: boolean
      empty?: boolean
    } & Held)
  /** `sent`: `ondrag` was called, so something has to take it back. */
  | ({ kind: 'items'; drag: Drag; sent: boolean } & Held)
  | ({ kind: 'box'; box: Box } & Held)
  | ({ kind: 'seek'; at: number } & Held)
  | ({ kind: 'range'; range: Span } & Held)
  | ({ kind: 'pin'; pin: string; at: number } & Held)
  /** A held arrow key. */
  | { kind: 'nudge'; drag: Drag; sent: boolean }

export type Message =
  | { say: 'pick'; pick: Picked }
  | { say: 'click'; hit: Hit }
  | { say: 'drag' | 'commit'; drag: Drag }
  | { say: 'cancel' }
  | { say: 'seek'; at: number; done: boolean }
  | { say: 'range'; range: Span | undefined }
  | { say: 'pin'; pin: string; at: number }

export type Step = [next: Gesture | undefined, messages: Message[]]

/** The left button goes down. */
export function press(hit: Hit, from: Point, keys: Modifiers, scene: Scene): Step {
  const { can, playhead } = scene
  const held: Held = {
    hit,
    from,
    grab: scene.axis.toTime(from.x),
    keys,
    pivot: playhead === undefined ? undefined : roundEven(playhead),
  }
  const seek = (): Step => {
    if (!can.seek) return [{ kind: 'press', click: true, ...held }, []]
    const at = seekTo(held, from, scene)
    return [{ kind: 'seek', at, ...held }, [{ say: 'seek', at, done: false }]]
  }
  if (hit.on === 'ruler') {
    if (hit.pin !== undefined && can.pin) return [{ kind: 'press', next: 'pin', click: false, ...held }, []]
    if (keys.shift && can.range) return [{ kind: 'press', next: 'range', click: false, ...held }, []]
    return seek()
  }
  if (hit.on === 'mark' || (hit.on === 'bar' && !hit.bar.locked)) {
    const { id } = hit.on === 'mark' ? hit.mark : hit.bar
    const kind = pickBy(keys, hit, scene)
    if (kind === 'toggle') return [{ kind: 'press', click: false, ...held }, [{ say: 'pick', pick: { kind, id } }]]
    // A drag moves what is selected, so this one has to be
    const next = can.edit && draggable(hit) && (hit.selected || can.pick) ? 'items' : undefined
    if (hit.selected) {
      // It may become a drag of all that is selected, so the choice of this one waits for the release
      return [{ kind: 'press', next, click: true, collapse: kind === 'only' ? id : undefined, ...held }, []]
    }
    return [{ kind: 'press', next, click: true, ...held }, [{ say: 'pick', pick: { kind, id } }]]
  }
  // Under the last row it goes on as in that row
  const row = 'row' in hit ? scene.rows[hit.row] : scene.rows.at(-1)
  if (row?.empty === 'scrub') return seek()
  return [{ kind: 'press', next: can.pick && !scene.single ? 'box' : undefined, click: true, empty: true, ...held }, []]
}

/** What the modifiers make of a press. */
function pickBy(keys: Modifiers, hit: Hit, { single, gesture }: Pick<Scene, 'single' | 'gesture'>) {
  if (single) return 'only'
  if (keys.ctrl) return 'toggle'
  return keys.shift && gesture?.(keys, hit).kind !== 'scale' ? 'add' : 'only'
}

function draggable(hit: Hit): boolean {
  if (hit.on !== 'bar') return hit.on === 'mark'
  // The hit test finds only the ends that can be dragged
  return hit.part !== 'middle' || !!hit.bar.edit?.move
}

/** The pointer, the view or a modifier has changed. */
export function update(state: Gesture, to: Point, keys: Modifiers, scene: Scene): Step {
  if (state.kind === 'nudge') return [state, []]
  let now: Exclude<Gesture, { kind: 'nudge' }> = { ...state, keys }
  if (now.kind === 'press') {
    if (Math.hypot(to.x - now.from.x, to.y - now.from.y) < THRESHOLD) return [now, []]
    // From here on it is a drag, also when it comes back to where it began
    const { next, collapse: _, click: __, empty: ___, ...held } = now
    if (next === 'items') now = { ...held, kind: 'items', sent: false, drag: ask({ ...held, keys }, held.from, scene) }
    else if (next === 'box') now = { ...held, kind: 'box', box: boxTo(held, to, scene) }
    else if (next === 'range') now = { ...held, kind: 'range', range: rangeTo(held, to, scene) }
    else if (next === 'pin' && held.hit.on === 'ruler') now = { ...held, kind: 'pin', pin: held.hit.pin!, at: NaN }
    else return [{ ...held, kind: 'press', click: false }, []]
  }
  switch (now.kind) {
    case 'items': {
      const drag = ask(now, to, scene)
      if (same(drag, now.drag)) return [now, []]
      return [{ ...now, drag, sent: true }, [{ say: 'drag', drag }]]
    }
    case 'box':
      return [{ ...now, box: boxTo(now, to, scene) }, []]
    case 'range':
      return [{ ...now, range: rangeTo(now, to, scene) }, []]
    case 'pin':
      return [{ ...now, at: pinTo(now, now.pin, to, scene) }, []]
    case 'seek': {
      const at = seekTo(now, to, scene)
      return at === now.at ? [now, []] : [{ ...now, at }, [{ say: 'seek', at, done: false }]]
    }
  }
}

/** The button or the arrow key was let go. */
export function release(state: Gesture, scene: Scene): Message[] {
  switch (state.kind) {
    case 'press': {
      if (!state.click) return state.next === 'range' ? [{ say: 'range', range: undefined }] : []
      const messages: Message[] = []
      if (state.collapse !== undefined) messages.push({ say: 'pick', pick: { kind: 'only', id: state.collapse } })
      else if (state.empty && pickBy(state.keys, state.hit, scene) === 'only') {
        messages.push({ say: 'pick', pick: { kind: 'none' } })
      }
      return [...messages, { say: 'click', hit: state.hit }]
    }
    case 'items':
    case 'nudge':
      if (isNothing(state.drag)) return abort(state)
      return [{ say: 'commit', drag: state.drag }]
    case 'box': {
      const pick = boxed(state, scene)
      return pick ? [{ say: 'pick', pick }] : []
    }
    case 'seek':
      return [{ say: 'seek', at: state.at, done: true }]
    case 'range': {
      const { start, end } = state.range
      return [{ say: 'range', range: start === end ? undefined : state.range }]
    }
    case 'pin': {
      const pin = scene.pins.find(({ id }) => id === state.pin)
      return pin && pin.at !== state.at ? [{ say: 'pin', pin: state.pin, at: state.at }] : []
    }
  }
}

/** Escape, or something broke it off. `gone`: what it was on isn't shown any more. */
export function abort(state: Gesture, gone = false): Message[] {
  if ((state.kind === 'items' || state.kind === 'nudge') && state.sent) return [{ say: 'cancel' }]
  // The playhead stays where it was dragged to, as in C#
  if (state.kind === 'seek' && !gone) return [{ say: 'seek', at: state.at, done: true }]
  return []
}

/** An arrow key, down for the first time or repeating. All of it is one drag. */
export function nudge(state: Gesture | undefined, id: ItemId, by: number, scene: Scene): Step {
  if (state && state.kind !== 'nudge') return [state, []]
  const before = state ?? { kind: 'nudge', drag: { kind: 'move', id, by: 0, copy: false }, sent: false }
  const so = before.drag.kind === 'move' ? before.drag.by : 0
  const wanted: Drag = { kind: 'move', id, by: so + by, copy: false }
  const drag = scene.limit?.(wanted) ?? wanted
  if (same(drag, before.drag)) return [before, []]
  return [{ kind: 'nudge', drag, sent: true }, [{ say: 'drag', drag }]]
}

/** For the text beside the pointer. */
export function draggedBy(state: Gesture | undefined): Dragged | undefined {
  if (state?.kind === 'items') return state.drag
  if (state?.kind === 'pin') return { kind: 'pin', pin: state.pin, at: state.at }
  if (state?.kind === 'range') return { kind: 'range', range: state.range }
  return undefined
}

const same = (a: Drag, b: Drag) => JSON.stringify(a) === JSON.stringify(b)

/** Whether anything changes by it is for Rust to say: a scale may round to the same frames, and not all may be loaded here. */
const isNothing = (drag: Drag) => (drag.kind === 'scale' ? drag.factor === 1 : drag.by === 0)

function ask({ hit, grab, keys, pivot }: Held, to: Point, { axis, gesture, limit }: Scene): Drag {
  const { id } = hit.on === 'bar' ? hit.bar : (hit as Extract<Hit, { on: 'mark' }>).mark
  const part = hit.on === 'bar' ? hit.part : 'middle'
  const { kind, copy = false, exact = false } = gesture?.(keys, hit) ?? {}
  const at = axis.toTime(to.x)
  const by = exact ? at - grab : roundEven(at - grab)
  let drag: Drag
  if (part !== 'middle') drag = { kind: part, id, by }
  else if (kind === 'scale' && pivot !== undefined) {
    // Right at the playhead there is nothing to measure by
    const close = Math.abs(grab - pivot) < 2 * axis.perPixel
    drag = { kind: 'scale', id, pivot, factor: close ? 1 : scaleFactor(pivot, grab, at), copy }
  } else drag = { kind: 'move', id, by, copy }
  return limit?.(drag) ?? drag
}

/** Rounded first, so that the very end can be reached when it isn't on a whole frame. */
function seekTo({ hit, keys }: Held, { x }: Point, { axis, seekable, snapSeek, gesture }: Scene): number {
  const at = axis.toTime(x)
  const exact = !snapSeek || gesture?.(keys, hit).exact
  return clamp(exact ? at : roundEven(at), seekable.start, seekable.end)
}

function boxTo({ grab, from }: Held, to: Point, { axis }: Scene): Box {
  const at = axis.toTime(to.x)
  return {
    span: { start: Math.min(grab, at), end: Math.max(grab, at) },
    top: Math.min(from.y, to.y),
    bottom: Math.max(from.y, to.y),
  }
}

/** The rows of a box: those it touches, or those whose middle is inside. */
export function boxed(
  { box: { span, top, bottom }, keys, hit }: { box: Box; keys: Modifiers; hit: Hit },
  scene: Pick<Scene, 'line' | 'rows' | 'boxBy' | 'single' | 'gesture'>,
): Extract<Picked, { kind: 'none' | 'box' }> | undefined {
  const { line, rows, boxBy } = scene
  const [from, to] = [top / line, bottom / line]
  const [low, high] =
    boxBy === 'centre' ? [Math.ceil(from - 0.5), Math.floor(to - 0.5)] : [Math.floor(from), Math.ceil(to) - 1]
  const first = Math.max(low, 0)
  const last = Math.min(high, rows.length - 1)
  const add = pickBy(keys, hit, scene) !== 'only'
  // A box beside all rows
  if (first > last) return add ? undefined : { kind: 'none' }
  return { kind: 'box', rows: [first, last], span, add }
}

function rangeTo({ grab }: Held, { x }: Point, { axis, seekable }: Scene): Span {
  const frame = (at: number) => clamp(roundEven(at), seekable.start, seekable.end)
  const [a, b] = [frame(grab), frame(axis.toTime(x))]
  return { start: Math.min(a, b), end: Math.max(a, b) }
}

/** By how far it was dragged, not to where the pointer is: a press beside its tip moves nothing. */
function pinTo({ grab }: Held, id: string, { x }: Point, { axis, pins }: Scene): number {
  const pin = pins.find((pin) => pin.id === id)
  if (!pin) return NaN
  return Math.max(pin.at + roundEven(axis.toTime(x) - grab), pin.least ?? -Infinity)
}

/**
 * How many pixels the view goes on in a frame of the screen while a drag is held near an edge, on a track from 0 to `size`.
 * Where it was pressed is not near yet, or taking hold of something at the edge would already move everything.
 */
export function runOn(at: number, pressed: number, size: number, edge: number): number {
  const low = Math.min(edge, pressed)
  const high = Math.max(size - edge, pressed)
  const over = at < low ? at - low : at > high ? at - high : 0
  return clamp(over, -3 * edge, 3 * edge) / 2 + 0
}
