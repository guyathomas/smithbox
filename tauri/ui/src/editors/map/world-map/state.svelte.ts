import { callApp, onEvent } from '$lib/api'
import { report, settingsOf } from '$lib/shell'
import type { MapInfoLayer, WorldMapSource } from '../../../bindings/ed-maptools/world_map'
import type { BindingInfo, MousebindId, Settings } from '../../../bindings/sb-settings/settings'
import { perView } from '../ui/per-view'
import type { Camera, Point } from './geometry'

const settingKeys = [
  'WorldMapDisplayTiles',
  'WorldMapDisplaySmallTiles',
  'WorldMapDisplayMediumTiles',
  'WorldMapDisplayLargeTiles',
  'WorldMapDisplayUnderground',
  'WorldMapFilter_RestrictBySource',
  'MapInfo_BrushSize',
  'MapInfo_Opacity',
  'MapInfo_HighlightSelected',
  'MapInfo_ShowTileOutlines',
] as const satisfies readonly (keyof Settings)[]
/** Call it while the component is made. */
export const useSettings = () => settingsOf(settingKeys)
export type WorldMapSettings = ReturnType<typeof useSettings>

export type PaintTool = 'Brush' | 'Fill' | 'Pick'

/** What a pixel says when it has no row. */
export const NONE = 255

/** What the panel keeps while it isn't shown. */
export class WorldMapState {
  mode = $state<'map' | 'info'>('map')
  source = $state<WorldMapSource>()
  /** The names of the maps that were picked. */
  selected = $state.raw<string[]>([])
  /** Undefined until the image is there, and to put it in the middle again. */
  camera = $state.raw<Camera>()
  zoom = $state<number>()
  layer = $state<MapInfoLayer>('Weather')
  tool = $state<PaintTool>('Brush')
  value = $state(NONE)
}
export const stateOf = perView(() => new WorldMapState())

/** A stroke that isn't in the files yet. */
export interface Stroke {
  layer: MapInfoLayer
  size: number
  value: number
  /** In pixels of the map information. */
  points: Point[]
}

let mouse = $state.raw<Partial<Record<MousebindId, BindingInfo[]>>>({})
let isWatched = false
async function loadMouse() {
  const table = await callApp('settings/keybinds')
  mouse = Object.fromEntries(table.mouse.map(({ id, bindings }) => [id, bindings]))
}
/** Reads what the buttons of the mouse do, now and whenever the user changes it. */
export function watchMouse() {
  loadMouse().catch(report)
  if (isWatched) return
  isWatched = true
  onEvent('settings-changed', () => loadMouse().catch(report))
}

export const mouseText = (id: MousebindId) => mouse[id]?.[0]?.text ?? ''

/** As with keys, one that the action doesn't ask for doesn't stop it. */
export const isPress = (id: MousebindId, event: PointerEvent | MouseEvent) =>
  mouse[id]?.some(
    ({ key, ctrl, shift, alt }) =>
      key === event.button &&
      (!ctrl || event.ctrlKey || event.metaKey) &&
      (!shift || event.shiftKey) &&
      (!alt || event.altKey),
  ) ?? false
