/** How far a texture is zoomed in (`TexViewerZoom.cs`), and what of it is on screen. */
const STEP = 0.1
const [SMALLEST, LARGEST] = [0.1, 10]

// Without the rounding, ten steps up and down again wouldn't end at 1
const step = (zoom: number, by: number) => Math.min(LARGEST, Math.max(SMALLEST, Math.round((zoom + by) * 100) / 100))
export const zoomIn = (zoom: number) => step(zoom, STEP)
export const zoomOut = (zoom: number) => step(zoom, -STEP)

interface Rect {
  x: number
  y: number
  width: number
  height: number
}
/** A part of a texture, in pixels of its largest level. */
export interface Part extends Rect {
  level: number
  /** What of it is on screen. The rest is there so that a little scrolling shows no gap. */
  shown: Rect
}

interface Screen {
  full: { width: number; height: number }
  levels: number
  /** Null for the one that fits the zoom. */
  level: number | null
  zoom: number
  left: number
  top: number
  width: number
  height: number
  /** Pixels of the screen in one of the page. */
  dpr: number
}

/** The most pixels that Rust gives in each direction. */
const LONGEST = 4096

/** The smallest level that still has a pixel for each one of the screen. */
export const levelFor = (zoom: number, levels: number) =>
  Math.min(levels - 1, zoom >= 1 ? 0 : Math.floor(Math.log2(1 / zoom)))

export function partOf({ full, levels, level: chosen, zoom, left, top, width, height, dpr }: Screen): Part {
  const level = chosen ?? levelFor(zoom * dpr, levels)
  const most = LONGEST * 2 ** level
  const range = (start: number, length: number, end: number) => {
    const first = Math.min(end - 1, Math.max(0, Math.floor(start / zoom)))
    const last = Math.max(first + 1, Math.min(end, Math.ceil((start + length) / zoom)))
    const more = Math.max(0, Math.min((last - first) / 4, (most - (last - first)) / 2 - 1))
    // Whole pixels of the level
    const from = Math.max(0, Math.floor((first - more) / 2 ** level) * 2 ** level)
    const to = Math.min(end, Math.ceil(last + more), from + most)
    return { first, last: Math.min(last, to), from, to }
  }
  const [columns, rows] = [range(left, width, full.width), range(top, height, full.height)]
  return {
    level,
    x: columns.from,
    y: rows.from,
    width: columns.to - columns.from,
    height: rows.to - rows.from,
    shown: {
      x: columns.first,
      y: rows.first,
      width: columns.last - columns.first,
      height: rows.last - rows.first,
    },
  }
}

/** The pixel at a place on the zoomed texture, or undefined beside it. */
export function toPixel(x: number, y: number, zoom: number, full: { width: number; height: number }) {
  const [column, row] = [Math.floor(x / zoom), Math.floor(y / zoom)]
  return column >= 0 && row >= 0 && column < full.width && row < full.height ? { x: column, y: row } : undefined
}
