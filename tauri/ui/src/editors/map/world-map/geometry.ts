import type { WorldMapTile } from '../../../bindings/ed-maptools/world_map'

export type Point = [x: number, y: number]

/** Where the upper left corner of the image is, and how many pixels of the page one of the image takes. */
export interface Camera {
  x: number
  y: number
  zoom: number
}
export interface Box {
  width: number
  height: number
}

const STEP = 1.15
const [LEAST, MOST] = [0.02, 10]
/** How much of the image stays in sight, in pixels of the page. */
const MARGIN = 64

/** The whole image is about this large at first. */
export const firstZoom = (size: number) => 840 / size

export const centered = (size: number, zoom: number, box: Box): Camera => ({
  x: (box.width - size * zoom) / 2,
  y: (box.height - size * zoom) / 2,
  zoom,
})

const clamp = (value: number, least: number, most: number) => Math.max(least, Math.min(value, most))

/** Keeps a part of the image in sight. */
export const inSight = ({ x, y, zoom }: Camera, size: number, box: Box): Camera => ({
  x: clamp(x, MARGIN - size * zoom, Math.max(box.width - MARGIN, MARGIN - size * zoom)),
  y: clamp(y, MARGIN - size * zoom, Math.max(box.height - MARGIN, MARGIN - size * zoom)),
  zoom,
})

/** The place under the pointer stays where it is. */
export function zoomed(camera: Camera, steps: number, [x, y]: Point): Camera {
  const zoom = clamp(camera.zoom * STEP ** steps, LEAST, MOST)
  const by = zoom / camera.zoom
  return { x: x - (x - camera.x) * by, y: y - (y - camera.y) * by, zoom }
}

/** The place on the image that is at a place of the page. */
export const onImage = ({ x, y, zoom }: Camera, [atX, atY]: Point): Point => [(atX - x) / zoom, (atY - y) / zoom]

export const isInside = ({ x, y, size }: WorldMapTile, [atX, atY]: Point) =>
  atX > x && atX < x + size && atY > y && atY < y + size

/** The pixels of a tile of map information in each direction. */
export const PIXELS = 256

/** Map information is counted from where column 0 and row 0 begin, which is off the image. */
export interface InfoGrid {
  x: number
  y: number
  size: number
}
/** From any of the tiles. */
export const gridOf = (tile: { x: number; y: number; size: number; column: number; row: number }): InfoGrid => ({
  x: tile.x - tile.column * tile.size,
  y: tile.y + tile.row * tile.size,
  size: tile.size,
})
/** The pixel of the map information at a place on the image, with what is after the comma. */
export const toInfo = ({ x, y, size }: InfoGrid, [atX, atY]: Point): Point => [
  ((atX - x) / size) * PIXELS,
  ((atY - y) / size) * PIXELS,
]
export const fromInfo = ({ x, y, size }: InfoGrid, [atX, atY]: Point): Point => [
  x + (atX / PIXELS) * size,
  y + (atY / PIXELS) * size,
]
