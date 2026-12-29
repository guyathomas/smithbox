import type { Block, WorldCell, Layer, Palette, Sheet, TileInfo } from '../../../bindings/ed-maptools/world'

export type Point = [number, number]
export type Rect = { x: number; y: number; size: number }
export type Bounds = { x: number; y: number; right: number; bottom: number }
export type Tool = 'Brush' | 'Fill' | 'Pick'
export type Overlay = {
  layer: Layer
  value: number
  size: number
  tool: Tool
  outlines: boolean
  colors: Uint8ClampedArray
  tiles: TileInfo[]
}
export const inBounds = (r: Rect, b: Bounds) =>
  r.x + r.size > b.x && r.y + r.size > b.y && r.x < b.right && r.y < b.bottom
export const contains = (r: Rect, [x, y]: Point) => x >= r.x && x < r.x + r.size && y >= r.y && y < r.y + r.size
export const labelPoint = (tile: Rect): Point => [tile.x + tile.size / 2, tile.y + tile.size / 2]
// WorldMapTool.cs uses logical pixels. The browser already scales them for the display.
export const initialZoom = (size: number) => 840 / size

/** One step per wheel event. Keep the point under the cursor stationary in both directions. */
export function zoomAt(scale: number, pan: Point, cursor: Point, steps: number) {
  const zoom = Math.max(0.02, Math.min(10, scale * 1.15 ** steps))
  const ratio = zoom / scale
  const origin: Point = [cursor[0] - (cursor[0] - pan[0]) * ratio, cursor[1] - (cursor[1] - pan[1]) * ratio]
  return { zoom, pan: origin }
}

export function clampPan(offset: number, canvas: number, image: number) {
  const margin = Math.min(64, canvas / 2, image / 2)
  return Math.min(canvas - margin, Math.max(margin - image, offset))
}

export function levelFor(sheet: Sheet, zoom: number) {
  for (let i = sheet.scales.length - 1; i >= 1; i--) if (sheet.scales[i]! >= zoom) return i
  return 0
}
export function rect(sheet: Sheet, cell: WorldCell): Rect {
  const scale = sheet.scales[cell.level]!
  const size = 256 / scale
  return { x: cell.x * size, y: (Math.ceil((sheet.size * scale) / 256) - 1 - cell.y) * size, size }
}
export function underCursor(blocks: Block[], point: Point) {
  return blocks
    .filter((block) => contains(block, point))
    .sort((a, b) => a.level - b.level || a.name.localeCompare(b.name))
}
// L0 has one pixel per metre. Each large tile is 1024 m across and stores 256 pixels.
export const tileRect = (tile: Pick<TileInfo, 'x' | 'y'>): Rect => ({
  x: tile.x * 1024 - 28 * 256,
  y: 61 * 256 - tile.y * 1024,
  size: 1024,
})
export const globalPixel = ([x, y]: Point): Point => [(x + 28 * 256) / 4, (y - 61 * 256) / 4]
export const imagePoint = ([x, y]: Point): Point => [4 * x - 28 * 256, 4 * y + 61 * 256]
export const tilePixel = ([x, y]: Point, tile: TileInfo): Point => [
  Math.floor(x) - tile.x * 256,
  Math.floor(y) + tile.y * 256,
]
export const slot = (layer: Layer) => (layer === 'Mimicry' ? 1 : 0)

export function lookup(palette: Palette | undefined, opacity: number, highlight: boolean, selected: number) {
  const colors = new Uint8ClampedArray(256 * 4)
  const normal = Math.floor(255 * opacity)
  for (let i = 0; i < 255; i++) colors.set([255, 0, 255, normal], 4 * i)
  for (const entry of palette?.entries ?? []) if (entry.id !== 255) colors.set(entry.color, entry.id * 4)
  if (highlight) {
    for (let i = 0; i < 255; i++) if (i !== selected) colors[4 * i + 3] = Math.floor(normal / 5)
    if (selected === 255) colors.set([255, 255, 255, normal], 4 * 255)
  }
  return colors
}

export function colored(plane: Uint8Array, colors: Uint8ClampedArray) {
  const surface = document.createElement('canvas')
  surface.width = surface.height = 256
  const ctx = surface.getContext('2d')!
  const image = ctx.createImageData(256, 256)
  const output = new Uint32Array(image.data.buffer)
  const lookup = new Uint32Array(colors.buffer, colors.byteOffset, 256)
  for (let i = 0; i < plane.length; i++) output[i] = lookup[plane[i]!]!
  ctx.putImageData(image, 0, 0)
  return surface
}
