import { expect, it } from 'vitest'
import type { Sheet, TileInfo } from '../../../bindings/ed-maptools/world'
import {
  clampPan,
  initialZoom,
  zoomAt,
  contains,
  globalPixel,
  imagePoint,
  inBounds,
  levelFor,
  lookup,
  rect,
  tilePixel,
  tileRect,
  underCursor,
} from './geometry'

it('keeps the cursor over the same point from the default map view to the zoom limits', () => {
  expect(initialZoom(10496) * 10496).toBeCloseTo(840)
  expect(initialZoom(1536) * 1536).toBeCloseTo(840)
  const next = zoomAt(0.5, [10, 20], [100, 100], 3)
  expect(next.zoom).toBeCloseTo(0.5 * 1.15 ** 3)
  expect(next.pan.map((origin) => Math.round((100 - origin) / next.zoom))).toEqual([180, 160])
  expect(zoomAt(0.5, [0, 0], [0, 0], 100).zoom).toBe(10)
  expect(zoomAt(0.5, [0, 0], [0, 0], -100).zoom).toBe(0.02)
})

it('keeps a reachable margin after panning, including in a narrow pane', () => {
  expect(clampPan(-2000, 700, 900)).toBe(-836)
  expect(clampPan(1000, 700, 900)).toBe(636)
  expect(clampPan(-100, 700, 900)).toBe(-100)
  expect(clampPan(80, 80, 900)).toBe(40)
})

it('uses half-open tile edges and keeps information pixels continuous across north and east boundaries', () => {
  const tile: TileInfo = {
    doc: 1,
    version: 0,
    name: 'm60_08_10_02',
    x: 8,
    y: 10,
    area: 60,
    dirty: false,
    errors: [null, null],
  }
  const bounds = tileRect(tile)
  const { x, y } = bounds
  expect([x, y]).toEqual([1024, 5376])
  expect(tilePixel(globalPixel([x, y]), tile)).toEqual([0, 0])
  expect(tilePixel(globalPixel([x + 1023.999, y + 1023.99]), tile)).toEqual([255, 255])
  expect(tilePixel(globalPixel([x + 1024, y - 0.001]), { ...tile, x: 9, y: 11 })).toEqual([0, 255])
  expect(imagePoint(globalPixel([x + 1024, y - 1]))).toEqual([x + 1024, y - 1])
  expect(contains(bounds, [x + 1024, y])).toBe(false)
  expect(inBounds(bounds, { x: x + 1024, y, right: x + 3000, bottom: y + 50 })).toBe(false)
})

it('keeps overlapping map choices in size order and selects the closest finer sheet', () => {
  const small = { x: 0, y: 0, level: 0, size: 256, name: 'm60_28_64_00', alias: '', area: 60, variant: 0 }
  const large = { ...small, level: 2, size: 1024, name: 'm60_07_16_02' }
  expect(underCursor([large, small], [1, 1])).toEqual([small, large])
  expect(underCursor([large, small], [256, 0])).toEqual([large])
  const sheet: Sheet = { cells: [], scales: [1, 0.5, 0.25], size: 10496 }
  expect(levelFor(sheet, 0.25)).toBe(2)
  expect(levelFor(sheet, 0.26)).toBe(1)
  expect(levelFor(sheet, 2)).toBe(0)
  expect(rect(sheet, { map: 'M00', x: 1, y: 0, level: 2 })).toEqual({ x: 1024, y: 10240, size: 1024 })
})

it('distinguishes blank pixels from unknown IDs and highlights only the selected ID', () => {
  const palette = {
    param: '',
    entries: [{ id: 1, color: [1, 2, 3] as [number, number, number], name: '', fields: [] }],
  }
  expect([...lookup(palette, 0.6, false, 0).slice(0, 8)]).toEqual([255, 0, 255, 153, 1, 2, 3, 153])
  expect([...lookup(palette, 0.6, true, 1).slice(0, 8)]).toEqual([255, 0, 255, 30, 1, 2, 3, 153])
  expect([...lookup(palette, 0.6, true, 1).slice(-4)]).toEqual([0, 0, 0, 0])
  expect([...lookup(palette, 0.6, true, 255).slice(-4)]).toEqual([255, 255, 255, 153])
})
