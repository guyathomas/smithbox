import { expect, test, vi } from 'vitest'
import { axisOf, clampGroup } from '../axis'
import {
  abort,
  boxed,
  nudge,
  press,
  release,
  runOn,
  update,
  type Gesture,
  type Message,
  type Point,
  type Scene,
} from '../gestures'
import type { Bar, Drag, Hit, Modifiers } from '../types'

const none: Modifiers = { shift: false, ctrl: false, alt: false }
const shift = { ...none, shift: true }
const ctrl = { ...none, ctrl: true }
const alt = { ...none, alt: true }

/** 10 pixels a frame, rows of 20 pixels. */
const scene = (more: Partial<Scene> = {}): Scene => ({
  axis: axisOf({ start: 0, span: 100 }, 1000),
  seekable: { start: 0, end: 90.25 },
  playhead: 50.4,
  rows: ['a', 'b', 'c'].map((id) => ({ id, label: id })),
  line: 20,
  pins: [{ id: 'end', at: 80, least: 2 }],
  snapSeek: true,
  boxBy: 'touch',
  single: false,
  gesture: undefined,
  limit: undefined,
  can: { pick: true, edit: true, seek: true, range: true, pin: true },
  ...more,
})
const one: Bar = { id: 7, row: 0, start: 10, end: 20, color: '', edit: { move: true, start: true, end: true } }
const bar = (more: Partial<Extract<Hit, { on: 'bar' }>> = {}): Hit => ({
  on: 'bar',
  bar: one,
  row: 0,
  at: 15,
  part: 'middle',
  selected: false,
  ...more,
})
const mark: Hit = { on: 'mark', mark: { id: 'key', row: 1, at: 60, color: '' }, row: 1, at: 60, selected: true }
const track: Hit = { on: 'track', row: 1, at: 30 }

/** Presses, goes through the points and lets go. Gives what was told after the press, by the end and all of it. */
function play(hit: Hit, from: Point, path: (Point | Modifiers)[], keys = none, using = scene()) {
  let [state, messages] = press(hit, from, keys, using)
  const atPress = messages
  const all = [...messages]
  let point = from
  for (const next of path) {
    if ('x' in next) point = next
    else keys = next
    ;[state, messages] = update(state!, point, keys, using)
    all.push(...messages)
  }
  const atEnd = release(state!, using)
  return { atPress, atEnd, all: [...all, ...atEnd], state: state! }
}
const only = (id: string | number): Message => ({ say: 'pick', pick: { kind: 'only', id } })
const move = (by: number, more: Partial<Drag> = {}) => ({ kind: 'move', id: 7, by, copy: false, ...more }) as Drag

test('an item is picked at the press, and once more pressed it can be dragged with the others', () => {
  const free = play(bar(), { x: 150, y: 10 }, [])
  expect(free.atPress).toEqual([only(7)])
  expect(free.atEnd).toEqual([{ say: 'click', hit: bar() }])
  const chosen = play(bar({ selected: true }), { x: 150, y: 10 }, [])
  expect(chosen.atPress).toEqual([])
  // The others go only when it was no drag
  expect(chosen.atEnd).toEqual([only(7), { say: 'click', hit: bar({ selected: true }) }])
  const dragged = play(bar({ selected: true }), { x: 150, y: 10 }, [{ x: 181, y: 10 }])
  expect(dragged.all).toEqual([
    { say: 'drag', drag: move(3) },
    { say: 'commit', drag: move(3) },
  ])
})

test('Ctrl toggles and starts no drag; Shift adds', () => {
  for (const selected of [true, false]) {
    const { all } = play(bar({ selected }), { x: 150, y: 10 }, [{ x: 300, y: 10 }], ctrl)
    expect(all).toEqual([{ say: 'pick', pick: { kind: 'toggle', id: 7 } }])
  }
  expect(play(bar(), { x: 150, y: 10 }, [], shift).atPress).toEqual([{ say: 'pick', pick: { kind: 'add', id: 7 } }])
  // Of several selected ones none is dropped by it
  expect(play(bar({ selected: true }), { x: 150, y: 10 }, [], shift).all).toEqual([
    { say: 'click', hit: bar({ selected: true }) },
  ])
})

test('where Shift scales, as in the Animation Editor, it adds nothing', () => {
  const using = scene({ gesture: ({ shift }) => ({ kind: shift ? 'scale' : undefined }) })
  expect(play(bar(), { x: 150, y: 10 }, [], shift, using).atPress).toEqual([only(7)])
  const chosen = bar({ selected: true })
  expect(play(chosen, { x: 150, y: 10 }, [], shift, using).atEnd).toEqual([only(7), { say: 'click', hit: chosen }])
  expect(play(track, { x: 300, y: 30 }, [], shift, using).atEnd).toEqual([
    { say: 'pick', pick: { kind: 'none' } },
    { say: 'click', hit: track },
  ])
  const box = (keys: Modifiers) => play(track, { x: 300, y: 30 }, [{ x: 200, y: 5 }], keys, using).all
  expect(box(shift)).toMatchObject([{ pick: { kind: 'box', add: false } }])
  expect(box(ctrl)).toMatchObject([{ pick: { kind: 'box', add: true } }])
})

test('where only one item can be selected, modifiers change nothing, and there is no box', () => {
  const using = scene({ single: true })
  for (const keys of [none, shift, ctrl]) {
    for (const selected of [true, false]) {
      const { all } = play(bar({ selected }), { x: 150, y: 10 }, [{ x: 180, y: 10 }], keys, using)
      const drag = [
        { say: 'drag', drag: move(3) },
        { say: 'commit', drag: move(3) },
      ]
      expect(all).toEqual(selected ? drag : [only(7), ...drag])
    }
    expect(play(track, { x: 300, y: 30 }, [{ x: 200, y: 5 }], keys, using).all).toEqual([])
  }
})

test('where nothing can be picked there is no box, and only what is selected can be dragged', () => {
  const can = { pick: false, edit: true, seek: true, range: true, pin: true }
  const using = scene({ can })
  const [state] = press(track, { x: 300, y: 30 }, none, using)
  expect(update(state!, { x: 200, y: 5 }, none, using)[0]!.kind).toBe('press')
  const path = [{ x: 180, y: 10 }]
  expect(play(bar(), { x: 150, y: 10 }, path, none, using).atEnd).toEqual([])
  expect(play(bar({ selected: true }), { x: 150, y: 10 }, path, none, using).atEnd).toHaveLength(1)
})

test('below four pixels it is a click, and beyond them never again', () => {
  const near = play(bar({ selected: true }), { x: 150, y: 10 }, [{ x: 153, y: 12 }])
  expect(near.atEnd).toEqual([only(7), { say: 'click', hit: bar({ selected: true }) }])
  const back = play(bar({ selected: true }), { x: 150, y: 10 }, [
    { x: 160, y: 10 },
    { x: 150, y: 10 },
  ])
  // What `ondrag` showed is taken back, and that is no edit and no click
  expect(back.all).toEqual([{ say: 'drag', drag: move(1) }, { say: 'drag', drag: move(0) }, { say: 'cancel' }])
  const unseen = play(bar({ selected: true }), { x: 150, y: 10 }, [{ x: 154, y: 10 }])
  expect(unseen.all).toEqual([])
})

test.for([
  // Half to even, as Snap() in C#
  [150, 155, 0],
  [150, 165, 2],
  [150, 175, 2],
  [150, 125, -2],
  [153, 209, 6],
] as const)('moves by whole frames from where it was taken: %d to %d', ([from, to, by]) => {
  const { atEnd } = play(bar({ selected: true }), { x: from, y: 10 }, [{ x: to, y: 10 }])
  expect(atEnd).toEqual(by ? [{ say: 'commit', drag: move(by) }] : [])
})

test('says something only when it is something new', () => {
  const path = [162, 163, 164, 171].map((x) => ({ x, y: 10 }))
  const { all } = play(bar({ selected: true }), { x: 150, y: 10 }, path)
  expect(all.map((message) => message.say)).toEqual(['drag', 'drag', 'commit'])
})

test('the ends of a bar', () => {
  for (const kind of ['start', 'end'] as const) {
    const { atEnd } = play(bar({ part: kind }), { x: 200, y: 10 }, [{ x: 230, y: 90 }])
    expect(atEnd).toEqual([{ say: 'commit', drag: { kind, id: 7, by: 3 } }])
  }
})

test('modifiers act without the pointer moving, and the release does what is shown', () => {
  const gesture: Scene['gesture'] = ({ alt, shift }) => ({ kind: shift ? 'scale' : undefined, copy: alt })
  const using = scene({ gesture })
  const { all } = play(mark, { x: 600, y: 30 }, [{ x: 640, y: 30 }, alt, shift, none], none, using)
  const drag = (more: Partial<Drag>) => ({ kind: 'move', id: 'key', copy: false, ...more })
  expect(all.map((message) => 'drag' in message && message.drag)).toEqual([
    drag({ by: 4 }),
    drag({ by: 4, copy: true }),
    // About the playhead's whole frame: from ten to fourteen frames
    { kind: 'scale', id: 'key', pivot: 50, factor: 1.4, copy: false },
    drag({ by: 4 }),
    drag({ by: 4 }),
  ])
})

test('without snapping the distance is exact', () => {
  const using = scene({ gesture: ({ alt }) => ({ exact: alt }) })
  const { atEnd } = play(bar({ selected: true }), { x: 150, y: 10 }, [{ x: 163, y: 10 }], alt, using)
  expect(atEnd).toEqual([{ say: 'commit', drag: move(expect.closeTo(1.3) as unknown as number) }])
})

test('the playhead of the press is what is scaled about, also while it plays', () => {
  const using = scene({ gesture: () => ({ kind: 'scale' }) })
  const [state] = press(mark, { x: 600, y: 30 }, shift, using)
  const [next] = update(state!, { x: 700, y: 30 }, shift, { ...using, playhead: 90 })
  expect(next).toMatchObject({ drag: { pivot: 50, factor: 2 } })
  // Right beside it there is nothing to measure by
  const close = play({ ...mark, at: 50 }, { x: 501, y: 30 }, [{ x: 700, y: 30 }], shift, using)
  expect(close.atEnd).toEqual([])
})

test('the limit of the editor holds for what is told', () => {
  const limit = (drag: Drag): Drag =>
    drag.kind === 'move' ? { ...drag, by: clampGroup(drag.by, { start: 10, end: 20 }, { start: 0, end: 25 }) } : drag
  const path = [
    { x: 300, y: 10 },
    { x: 400, y: 10 },
    { x: 0, y: 10 },
  ]
  const { all } = play(bar({ selected: true }), { x: 150, y: 10 }, path, none, scene({ limit }))
  expect(all).toEqual([
    { say: 'drag', drag: move(5) },
    { say: 'drag', drag: move(-10) },
    { say: 'commit', drag: move(-10) },
  ])
})

test('what can’t be dragged isn’t, and a drag of it is no click', () => {
  const read = { ...one, edit: undefined }
  const { all } = play(bar({ bar: read, selected: true }), { x: 150, y: 10 }, [{ x: 200, y: 10 }])
  expect(all).toEqual([])
  const using = scene({ can: { pick: true, edit: false, seek: true, range: true, pin: true } })
  expect(play(bar({ selected: true }), { x: 150, y: 10 }, [{ x: 200, y: 10 }], none, using).all).toEqual([])
  expect(play(bar({ bar: read, selected: true }), { x: 150, y: 10 }, []).atEnd[0]).toEqual(only(7))
})

test('beside the items: a click selects nothing, a drag draws a box', () => {
  expect(play(track, { x: 300, y: 30 }, []).all).toEqual([
    { say: 'pick', pick: { kind: 'none' } },
    { say: 'click', hit: track },
  ])
  expect(play(track, { x: 300, y: 30 }, [], ctrl).all).toEqual([{ say: 'click', hit: track }])
  const box = (keys: Modifiers, more: Partial<Scene> = {}) =>
    play(track, { x: 300, y: 30 }, [{ x: 200, y: 5 }], keys, scene(more)).all
  expect(box(none)).toEqual([
    { say: 'pick', pick: { kind: 'box', rows: [0, 1], span: { start: 20, end: 30 }, add: false } },
  ])
  expect(box(ctrl)).toMatchObject([{ pick: { add: true } }])
  expect(box(shift)).toMatchObject([{ pick: { add: true } }])
  // The middle of a row is what counts
  expect(box(none, { boxBy: 'centre' })).toMatchObject([{ pick: { rows: [0, 1] } }])
})

test.for([
  [0, 20, 'touch', [0, 0]],
  [20, 40, 'touch', [1, 1]],
  [19, 41, 'touch', [0, 2]],
  [25, 25, 'touch', [1, 1]],
  [-30, 500, 'touch', [0, 2]],
  [11, 29, 'centre', undefined],
  [10, 30, 'centre', [0, 1]],
  [11, 30, 'centre', [1, 1]],
  [70, 90, 'touch', undefined],
] as const)('rows of a box from %d to %d by %s', ([top, bottom, boxBy, rows]) => {
  const pick = boxed({ box: { span: { start: 1, end: 2 }, top, bottom }, keys: none, hit: track }, scene({ boxBy }))
  expect(pick).toEqual(rows ? { kind: 'box', rows, span: { start: 1, end: 2 }, add: false } : { kind: 'none' })
  const added = boxed({ box: { span: { start: 1, end: 2 }, top, bottom }, keys: ctrl, hit: track }, scene({ boxBy }))
  if (!rows) expect(added).toBeUndefined()
})

test('a box stays on what it was drawn around while the view moves', () => {
  const [state] = press(track, { x: 300, y: 30 }, none, scene())
  const zoomed = scene({ axis: axisOf({ start: 20, span: 20 }, 1000) })
  const [next] = update(state!, { x: 600, y: 35 }, none, zoomed)
  expect(next).toMatchObject({ box: { span: { start: 30, end: 32 }, top: 30, bottom: 35 } })
})

test('the ruler and rows that scrub move the playhead at once', () => {
  const ruler: Hit = { on: 'ruler', at: 12.6 }
  const path = [126.4, 131, 5000].map((x) => ({ x, y: -10 }))
  expect(play(ruler, { x: 126, y: -10 }, path).all).toEqual([
    { say: 'seek', at: 13, done: false },
    // The very end, though it isn't on a whole frame
    { say: 'seek', at: 90.25, done: false },
    { say: 'seek', at: 90.25, done: true },
  ])
  const rows = [{ id: 'a', label: '', empty: 'scrub' as const }]
  for (const hit of [track, { on: 'below', at: 30 } as const, bar({ bar: { ...one, locked: true } })]) {
    const using = scene({ rows: [...rows, ...rows], snapSeek: false })
    expect(play(hit, { x: 305, y: 30 }, [], none, using).all).toEqual([
      { say: 'seek', at: 30.5, done: false },
      { say: 'seek', at: 30.5, done: true },
    ])
  }
  const exact = scene({ gesture: ({ alt }) => ({ exact: alt }) })
  expect(
    play(ruler, { x: 126, y: -10 }, [none], alt, exact).all.map((message) => 'at' in message && message.at),
  ).toEqual([expect.closeTo(12.6), 13, 13])
})

test('Shift on the ruler picks a range of whole frames, and a click clears it', () => {
  const ruler: Hit = { on: 'ruler', at: 30 }
  const range = (...path: Point[]) => play(ruler, { x: 304, y: -10 }, path, shift).all
  expect(range({ x: 206, y: -10 })).toEqual([{ say: 'range', range: { start: 21, end: 30 } }])
  expect(range()).toEqual([{ say: 'range', range: undefined }])
  expect(range({ x: 206, y: -10 }, { x: 300, y: -10 })).toEqual([{ say: 'range', range: undefined }])
  const without = scene({ can: { pick: true, edit: true, seek: true, range: false, pin: true } })
  expect(play(ruler, { x: 304, y: -10 }, [], shift, without).atPress).toMatchObject([{ say: 'seek' }])
})

test('a pin goes by as far as it is dragged, not to the pointer', () => {
  const pin: Hit = { on: 'ruler', at: 79.5, pin: 'end' }
  const from = { x: 795, y: -10 }
  // In C# a click beside its tip already asks for another length
  expect(play(pin, from, []).all).toEqual([])
  expect(play(pin, from, [{ x: 825, y: -10 }]).all).toEqual([{ say: 'pin', pin: 'end', at: 83 }])
  expect(play(pin, from, [{ x: 1500, y: -10 }]).all).toEqual([{ say: 'pin', pin: 'end', at: 150 }])
  expect(play(pin, from, [{ x: -900, y: -10 }]).all).toEqual([{ say: 'pin', pin: 'end', at: 2 }])
  expect(play(pin, from, [{ x: 825, y: 0 }, from]).all).toEqual([])
})

test('breaking off sends no edit, and takes back what was shown', () => {
  const after = (hit: Hit, from: Point, to: Point, keys = none) => {
    const [state] = press(hit, from, keys, scene())
    return update(state!, to, keys, scene())[0]!
  }
  expect(abort(after(bar(), { x: 150, y: 10 }, { x: 200, y: 10 }))).toEqual([{ say: 'cancel' }])
  expect(abort(after(bar(), { x: 150, y: 10 }, { x: 151, y: 10 }))).toEqual([])
  expect(abort(after(track, { x: 300, y: 30 }, { x: 400, y: 30 }))).toEqual([])
  const ruler: Hit = { on: 'ruler', at: 30 }
  expect(abort(after(ruler, { x: 300, y: -10 }, { x: 400, y: -10 }, shift))).toEqual([])
  expect(abort(after({ ...ruler, pin: 'end' }, { x: 300, y: -10 }, { x: 400, y: -10 }))).toEqual([])
  // The playhead stays where it was dragged to, but not on something else that is shown now
  const seeking = after(ruler, { x: 300, y: -10 }, { x: 400, y: -10 })
  expect(abort(seeking)).toEqual([{ say: 'seek', at: 40, done: true }])
  expect(abort(seeking, true)).toEqual([])
})

test('a held arrow key is one edit', () => {
  const limit = vi.fn((drag: Drag): Drag => (drag.kind === 'move' ? { ...drag, by: Math.min(drag.by, 12) } : drag))
  let state: Gesture | undefined
  const said: Message[] = []
  for (const by of [1, 1, 10, 1, 1, -1]) {
    const [next, messages] = nudge(state, 7, by, scene({ limit }))
    state = next
    said.push(...messages)
  }
  expect(said.map((message) => 'drag' in message && message.drag.kind === 'move' && message.drag.by)).toEqual([
    1, 2, 12, 11,
  ])
  expect(release(state!, scene())).toEqual([{ say: 'commit', drag: move(11) }])
  expect(abort(state!)).toEqual([{ say: 'cancel' }])
  // There and back
  const [there] = nudge(undefined, 7, 1, scene())
  expect(release(nudge(there, 7, -1, scene())[0]!, scene())).toEqual([{ say: 'cancel' }])
})

test.for([
  // On a track of 1000 pixels with edges of 28
  [500, 500, 0],
  [27, 500, -0.5],
  [-1000, 500, -42],
  [980, 500, 4],
  // Taken at the edge: not before it goes further out
  [10, 10, 0],
  [12, 10, 0],
  [4, 10, -3],
  [995, 990, 2.5],
] as const)('goes on at the edges: at %d, pressed at %d', ([at, pressed, by]) => {
  expect(runOn(at, pressed, 1000, 28)).toBe(by)
})
