// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, ErrorCode, FailedFile, HistoryId, SaveReport } from '../contract'

export type MapInfoArea = { 
/**
 * `m60` or `m61`.
 */
area: string, };

/**
 * A pixel, counted over all tiles.
 */
export type MapInfoAt = { area: string, x: number, y: number, };

export type MapInfoFill = { area: string, layer: MapInfoLayer, value: number, x: number, y: number, };

export type MapInfoInPalette = { search: string, exact: boolean, area: string, layer: MapInfoLayer, };

export type MapInfoLayer = "MapPiece" | "MapName" | "Weather" | "Mimicry";

export type MapInfoLayerInfo = { layer: MapInfoLayer, title: string, param: string, };

export type MapInfoPaletteOf = { area: string, layer: MapInfoLayer, };

export type MapInfoPixelsOf = { 
/**
 * That of the tile.
 */
stamp: number, layer: MapInfoLayer, };

/**
 * What is said of a pixel.
 */
export type MapInfoSpot = { 
/**
 * The tile and the pixel in it, or that there is none.
 */
text: string, 
/**
 * Empty without a tile.
 */
layers: Array<MapInfoSpotLayer>, };

export type MapInfoSpotLayer = { layer: MapInfoLayer, 
/**
 * Null when the tile doesn't have the layer.
 */
value: number | null, text: string, };

export type MapInfoState = { isOpen: boolean, tiles: Array<MapInfoTile>, 
/**
 * How many tiles of all areas are unsaved, and how many files couldn't be read.
 */
unsaved: number, failed: number, layers: Array<MapInfoLayerInfo>, history: HistoryId, };

export type MapInfoStroke = { area: string, layer: MapInfoLayer, 
/**
 * The diameter of the brush in pixels.
 */
size: number, value: number, 
/**
 * Where it went, in pixels counted over all tiles.
 */
points: Array<[number, number]>, };

export type MapInfoTile = { name: string, 
/**
 * Which large map it is.
 */
column: number, row: number, 
/**
 * Its upper left corner on the image of the world map, and how wide it is there.
 */
x: number, y: number, size: number, 
/**
 * Changes with its pixels, and comes back with them.
 */
stamp: number, isUnsaved: boolean, 
/**
 * The game doesn't use one of its pictures.
 */
hasErrors: boolean, };

export type MapInfoValue = { id: number, name: string, 
/**
 * Red, green and blue as in the row. The game doesn't read them.
 */
color: [number, number, number], 
/**
 * What else the row says.
 */
fields: Array<string>, };

export type WorldMapImage = { 
/**
 * Which image it is, for `map/world-map/picture`.
 */
image: string, 
/**
 * The width and height in pixels of the finest level.
 */
size: number, hasUnderground: boolean, 
/**
 * The finest first.
 */
levels: Array<WorldMapLevel>, };

export type WorldMapImageOf = { source: WorldMapSource, 
/**
 * The layer below the ground, where there is one.
 */
underground: boolean, };

export type WorldMapLevel = { 
/**
 * How large it is, the finest being 1.
 */
scale: number, 
/**
 * The row that is at the top. They count from below.
 */
topRow: number, 
/**
 * The columns and rows of the squares that there are.
 */
cells: Array<[number, number]>, };

export type WorldMapOfSource = { source: WorldMapSource, };

export type WorldMapPictureOf = { image: string, level: number, x: number, y: number, };

/**
 * An image of the world map.
 */
export type WorldMapSource = "LandsBetween" | "ShadowOfTheErdtree" | "Limveld" | "Mountaintops" | "Crater" | "RottedWoods" | "Noklateo" | "ForsakenHollows";

export type WorldMapSourceInfo = { source: WorldMapSource, 
/**
 * The key of its name.
 */
title: string, 
/**
 * The first part of the names of its maps, where there is map information: `m60`.
 */
area: string | null, };

/**
 * A map on the image, in pixels of its finest level.
 */
export type WorldMapTile = { name: string, alias: string, kind: WorldMapTileKind, x: number, y: number, size: number, 
/**
 * False for a map of another variant of Limveld.
 */
isOfSource: boolean, };

/**
 * How large a part of the world a map has. Each is twice as wide as the one before.
 */
export type WorldMapTileKind = "Small" | "Medium" | "Large";

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/world-map/sources': 'query',
  'map/world-map/tiles': 'query',
  'map/world-map/image': 'task',
  'map/world-map/picture': 'task',
  'map/map-info/open': 'task',
  'map/map-info/reload': 'task',
  'map/map-info/save': 'task',
  'map/map-info/state': 'query',
  'map/map-info/palette': 'query',
  'map/map-info/find': 'query',
  'map/map-info/at': 'query',
  'map/map-info/pixels': 'task',
  'map/map-info/paint': 'edit',
  'map/map-info/fill': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/world-map/sources': { args: null; result: Array<WorldMapSourceInfo> }
    'map/world-map/tiles': { args: WorldMapOfSource; result: Array<WorldMapTile> }
    'map/map-info/state': { args: MapInfoArea; result: MapInfoState }
    'map/map-info/palette': { args: MapInfoPaletteOf; result: Array<MapInfoValue> }
    'map/map-info/find': { args: MapInfoInPalette; result: Array<number> }
    'map/map-info/at': { args: MapInfoAt; result: MapInfoSpot }
    'map/map-info/paint': { args: MapInfoStroke; result: null }
    'map/map-info/fill': { args: MapInfoFill; result: null }
  }
  interface ProjectTasks {
    'map/world-map/image': { args: WorldMapImageOf; result: WorldMapImage }
    'map/world-map/picture': { args: WorldMapPictureOf; result: ArrayBuffer }
    'map/map-info/open': { args: null; result: null }
    'map/map-info/reload': { args: null; result: null }
    'map/map-info/save': { args: null; result: SaveReport }
    'map/map-info/pixels': { args: MapInfoPixelsOf; result: ArrayBuffer }
  }
}
