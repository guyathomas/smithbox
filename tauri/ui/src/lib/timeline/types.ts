/** What goes into a timeline and what comes out of it. */
import type { Snippet } from 'svelte'
import type { MenuItem } from '$lib/kit'
import type { Axis, Span } from './axis'

/**
 * From Rust, and the same again after an undo. No bar has the id of a mark. A mark that stands for several keys has an id of
 * its own. With `ondrag` an item keeps its id while it is moved; without, an id may be made of the row and the frame.
 */
export type ItemId = string | number

export interface Row {
  /** Unique in the timeline, and the same for the same row when the rows are made anew. */
  id: string
  label: string
  /** How far it is indented, in steps. */
  depth?: number
  tone?: 'dull' | 'active'
  /** Left out: there is nothing to fold. */
  open?: boolean
  /** What a press beside its bars and marks does: draw a box (left out) or move the playhead. */
  empty?: 'box' | 'scrub'
}

/** What ends before `extent` or begins after it isn't shown and can't be pressed. */
export interface Bar {
  id: ItemId
  row: number
  start: number
  /** Null: to the end, which then can't be dragged. */
  end: number | null
  label?: string
  /** For CSS, also `var(--name)`. */
  color: string
  selected?: boolean
  /** The one of several selected whose values the properties show. */
  primary?: boolean
  /** What can be dragged. Left out: nothing. */
  edit?: { move?: boolean; start?: boolean; end?: boolean }
  /** Can't be selected either: a press does what it does beside the bars. */
  locked?: boolean
  /** Paler, such as what a filter leaves out. */
  dull?: boolean
  /** Won't have any effect. */
  hatched?: boolean
  /** The colour of a triangle in the corner. */
  corner?: string
  outline?: string
  /** Times of small diamonds on the bar, which are only there to be seen. */
  points?: readonly number[]
}

export interface Mark {
  id: ItemId
  row: number
  at: number
  color: string
  shape?: 'diamond' | 'square'
  /** From its middle to its edge, in rem. */
  size?: number
  /** `some`: it stands for several keys, and not all of them are selected. */
  selected?: boolean | 'some'
}

/** Tinted over all rows and the ruler. With the same time twice and an `edge` it is a line. The ends may be infinite. */
export interface Band {
  from: number
  to: number
  color?: string
  /** The colour of a line at both ends. */
  edge?: string
  /** Over the bars and marks, not behind them. */
  over?: boolean
  /** False: only over the rows, such as for events that can only be looked at. The playhead can still be moved. */
  ruler?: boolean
}

/** A handle on the ruler, such as the end of a cut. */
export interface Pin {
  id: string
  at: number
  /** It can't be dragged below this. */
  least?: number
}

/** What is under the pointer. `at` is its exact time, not a whole frame. */
export type Hit =
  | { on: 'bar'; bar: Bar; row: number; at: number; part: 'start' | 'middle' | 'end'; selected: boolean }
  | { on: 'mark'; mark: Mark; row: number; at: number; selected: boolean }
  /** Beside the bars and marks of a row. */
  | { on: 'track'; row: number; at: number }
  /** Under the last row. */
  | { on: 'below'; at: number }
  | { on: 'ruler'; at: number; pin?: string }
  /** The name of a row. */
  | { on: 'label'; row: number }

/** What the user wants to have selected. */
export type Picked =
  | { kind: 'only' | 'toggle' | 'add'; id: ItemId }
  | { kind: 'none' }
  /**
   * In these rows, both included: bars that begin before `span.end` and end after `span.start`, and marks from `span.start`
   * to `span.end`. One that ends before it begins counts as if it ended there. No ids, because not all of them may be loaded.
   * `boxBy` is in the rows already.
   */
  | { kind: 'box'; rows: [first: number, last: number]; span: Span; add: boolean }

/**
 * What a drag asks for, on everything that is selected. A distance in frames and no new times, as Rust does the arithmetic. It
 * is a whole number unless `gesture` said `exact`.
 *
 * `id` is the item that was taken hold of. Rust must change nothing when it has that item and it isn't selected: the press may
 * have been refused, and then something else would be moved.
 */
export type Drag =
  | { kind: 'move'; id: ItemId; by: number; copy: boolean }
  /**
   * Each bar by itself: a frame of it is left at least, one that was shorter doesn't get longer, and one without an end keeps
   * none.
   */
  | { kind: 'start' | 'end'; id: ItemId; by: number }
  /** Of marks: each becomes `pivot + (at - pivot) * factor`, rounded half to even and kept inside of `extent`. */
  | { kind: 'scale'; id: ItemId; pivot: number; factor: number; copy: boolean }

/** Everything that can be read beside the pointer during a drag. */
export type Dragged = Drag | { kind: 'pin'; pin: string; at: number } | { kind: 'range'; range: Span }

/** As it was when the drag began. With `ondrag` the items and the extent change with it, so limits can't be measured by them. */
export interface Before {
  /**
   * From the first to the last of what is dragged. What has no end counts with its start. Only of what is loaded: with
   * `onwindow`, measure by the first and last frame of the selection in Rust.
   */
  selected: Span
  extent: Span
}

export interface Modifiers {
  shift: boolean
  /** Also Cmd on a Mac. */
  ctrl: boolean
  alt: boolean
}

/** What has to be loaded: what is seen and half as much on each side. */
export interface TimelineWindow {
  firstRow: number
  /** Not included. */
  lastRow: number
  from: number
  to: number
  /** Frames in a pixel, so that Rust can join marks that nobody could tell apart. */
  perPixel: number
}

/** For the keys that these have in every timeline. */
export interface TimelineActions {
  /** Space. */
  play?: () => void
  /** Left and Right, Comma and Period: one frame, or ten with Shift. */
  step?: (by: number) => void
  /** Home. */
  start?: () => void
  /** End. */
  end?: () => void
}

export interface TimelineProps<Target> {
  /** What all this belongs to. Edits get the one from when they began, and a new one breaks off a drag. */
  target: Target
  /** The name for screen readers. */
  label: string
  rows: readonly Row[]
  /** Later ones cover earlier ones. */
  bars?: readonly Bar[]
  marks?: readonly Mark[]
  bands?: readonly Band[]
  pins?: readonly Pin[]
  /** The range that is picked, for `onrange`. */
  range?: Span

  /** Everything that can be shown. May begin below 0. */
  extent: Span
  /** Where the playhead may be. */
  seekable: Span
  playhead?: number
  /** The view follows the playhead. */
  playing?: boolean
  /** Each key keeps its own zoom and place while the timeline is there. */
  viewKey?: string
  /** In rem, before any zoom. What is shown for the first time is as close as what was seen last. Left out: all fits. */
  frameWidth?: number

  /** The label at a time on the ruler. Left out: the frame. */
  tickLabel?: (at: number) => string
  /** The distances of labels that make sense, in frames. */
  tickSteps?: readonly number[]
  /** The column of names, in rem. 0: none. */
  gutter?: number
  /** In rem. */
  rowHeight?: number

  /** What the wheel does by itself: scroll the rows, and Ctrl zooms, or the other way round. Shift always pans. */
  wheel?: 'rows' | 'zoom'
  /** Whether the playhead is set on whole frames. */
  snapSeek?: boolean
  /** Whether a box is over the rows that it touches or over those whose middle is inside. */
  boxBy?: 'touch' | 'centre'
  /** Only one item at a time can be selected. A press picks it whatever the modifiers, and there is no box. */
  single?: boolean
  /** What the modifiers make of a drag. Shift adds to the selection unless it scales. */
  gesture?: (keys: Modifiers, hit: Hit) => { kind?: 'scale'; copy?: boolean; exact?: boolean }
  /**
   * The limits of the drag as a whole, so that what is shown is what Rust will do. See `clampGroup`. Those of each item by
   * itself belong in Rust.
   */
  limit?: (drag: Drag, before: Before) => Drag

  /** Give back the promise of the command: until then what was picked is shown as selected. Left out: nothing can be picked. */
  onpick?: (pick: Picked, target: Target) => unknown
  /** Released where it was pressed, after `onpick`. Not when Ctrl has added or removed an item. */
  onclick?: (hit: Hit) => void
  /** During a drag, each time it asks for something else. With it the timeline moves nothing itself: the items have to. */
  ondrag?: (drag: Drag, target: Target) => void
  /**
   * Once, at the release, and not when it was dragged back to where it began. Whether anything changes only Rust can say: a
   * scale may round to the same frames. Give back the promise of the command: until then the items are shown where they were
   * dropped. Left out: nothing can be dragged.
   */
  oncommit?: (drag: Drag, target: Target) => unknown
  /** What `ondrag` got isn't wanted after all. Give back the promise of the command: until then no row moves. */
  oncancel?: () => unknown
  /** `done` is false while the button is down. */
  onseek?: (at: number, done: boolean) => void
  /** Shift on the ruler. A press without a drag clears the range. */
  onrange?: (range: Span | undefined) => unknown
  /** A pin was dragged to there. It goes back until `pins` says otherwise. */
  onpin?: (pin: string, at: number, target: Target) => void
  onlabel?: (row: number, keys: Modifiers) => void
  onfold?: (row: number, open: boolean) => void
  /**
   * What is seen isn't loaded. For editors with tens of thousands of items. The next one waits for the promise. What has failed
   * is asked for again when the view changes.
   */
  onwindow?: (window: TimelineWindow) => unknown

  actions?: TimelineActions
  /** For the arrows: the item to move with everything that is selected. Undefined: the arrows step. */
  nudge?: (keys: Modifiers) => ItemId | undefined

  /** For a right click. An item that isn't selected is picked first. */
  menu?: (hit: Hit) => MenuItem[]
  /** Asked before `menu`. True: the editor has opened something of its own. */
  oncontext?: (hit: Hit, at: { x: number; y: number }) => boolean | void
  tip?: (hit: Hit) => string | undefined
  /** Shown beside the pointer during a drag. */
  readout?: (drag: Dragged) => string | undefined

  /** A pane under the rows with the same time axis. `left` is where its track begins, in pixels. */
  below?: Snippet<[axis: Axis, left: number]>
}
