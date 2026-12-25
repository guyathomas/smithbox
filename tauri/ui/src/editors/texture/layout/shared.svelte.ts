/** The layout of the sheet that a view shows (`LayoutEditor.cs`). */
import { resource, useProject, type Event } from '$lib/api'
import { useView } from '$lib/shell'
import type { CellInfo, CellRect, LayoutState } from '../../../bindings/ed-texture/layouts'
import { isChanged, isOf, isWritten } from '../ui/shared.svelte'

/** Call it while the component is made. */
export function useLayout() {
  const api = useProject()
  const view = useView()
  return resource(() => api.call('texture/layout/state', { view: view.view }), {
    outdated: (event: Event, value: LayoutState | undefined) =>
      isOf(event, api.id, view.view) || isWritten(event, api.id) || isChanged(event, api.id, value?.docs ?? []),
  })
}

export const isSame = (a: CellRect, b: CellRect) =>
  a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height

/** The cells with the same rectangle, which show the same picture. */
export const aliasesOf = (cells: readonly CellInfo[], { rect }: CellInfo) =>
  cells.filter((cell) => isSame(cell.rect, rect))

/** The smallest cell at a place of the sheet: some are inside others. */
export function cellAt(cells: readonly CellInfo[], x: number, y: number): CellInfo | undefined {
  let found: CellInfo | undefined
  for (const cell of cells) {
    const { rect } = cell
    if (x < rect.x || y < rect.y || x >= rect.x + rect.width || y >= rect.y + rect.height) continue
    if (!found || rect.width * rect.height < found.rect.width * found.rect.height) found = cell
  }
  return found
}

/** To the nearest multiple. */
export const snapTo = (value: number, snap: number) => Math.round(value / Math.max(1, snap)) * Math.max(1, snap)

/** In the order in which they are drawn: top left, top right, bottom right, bottom left. */
export const cornersOf = ({ x, y, width, height }: CellRect) => [
  { x, y },
  { x: x + width, y },
  { x: x + width, y: y + height },
  { x, y: y + height },
]

/** A rectangle whose corner was put somewhere else. It stays at least one pixel large. */
export function resized(rect: CellRect, corner: number, x: number, y: number): CellRect {
  let [left, top, right, bottom] = [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height]
  if (corner === 0 || corner === 3) left = Math.min(x, right - 1)
  else right = Math.max(x, left + 1)
  if (corner < 2) top = Math.min(y, bottom - 1)
  else bottom = Math.max(y, top + 1)
  return { x: left, y: top, width: right - left, height: bottom - top }
}

/** The rectangle between two places. */
export const between = (a: { x: number; y: number }, b: { x: number; y: number }): CellRect => ({
  x: Math.min(a.x, b.x),
  y: Math.min(a.y, b.y),
  width: Math.abs(a.x - b.x),
  height: Math.abs(a.y - b.y),
})
