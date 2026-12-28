// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, DocId, ErrorCode, FailedFile, SaveReport } from '../contract'

export type Block = { name: string, alias: string, area: number, variant: number, level: number, x: number, y: number, size: number, };

export type History = { revision: Revision, redo: boolean, };

export type Info = { revision: Revision | null, undo: boolean, redo: boolean, tiles: Array<TileInfo>, errors: Array<string>, };

export type Layer = "MapPiece" | "MapName" | "Weather" | "Mimicry";

export type Mode = { "Brush": { size: number, points: Array<[number, number]>, } } | { "Fill": { x: number, y: number, } };

export type Palette = { param: string, entries: Array<Swatch>, };

export type PaletteRequest = { area: number, layer: Layer, };

export type Plane = { doc: DocId, version: number, layer: Layer, };

export type Revert = { revision: Revision, doc: DocId, };

export type Revision = { first: DocId, version: number, };

export type Save = { revision: Revision, doc: DocId | null, };

export type SearchPalette = { area: number, layer: Layer, search: string, exact: boolean, };

export type Sheet = { cells: Array<WorldCell>, scales: Array<number>, size: number, };

export type Spot = { area: number, x: number, y: number, };

export type SpotLayer = { layer: Layer, value: number, name: string | null, };

export type Stroke = { revision: Revision, area: number, layer: Layer, value: number, tool: Mode, };

export type Swatch = { id: number, name: string, color: [number, number, number], fields: Array<string>, };

export type TileInfo = { doc: DocId, version: number, name: string, area: number, x: number, y: number, errors: [string | null, string | null], dirty: boolean, };

export type WorldCell = { map: string, level: number, x: number, y: number, };

export type WorldGame = "ER" | "NR";

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/world/game': 'query',
  'map/world/blocks': 'query',
  'map/world/open': 'task',
  'map/world/image': 'task',
  'map/world/load': 'task',
  'map/world/info': 'query',
  'map/world/palette': 'query',
  'map/world/plane': 'task',
  'map/world/at': 'query',
  'map/world/find': 'query',
  'map/world/paint': 'task',
  'map/world/history': 'edit',
  'map/world/save': 'task',
  'map/world/revert': 'task',
  'map/world/reload': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/world/game': { args: null; result: WorldGame | null }
    'map/world/blocks': { args: null; result: Array<Block> }
    'map/world/info': { args: null; result: Info | null }
    'map/world/palette': { args: PaletteRequest; result: Palette }
    'map/world/at': { args: Spot; result: Array<SpotLayer> }
    'map/world/find': { args: SearchPalette; result: Array<number> }
    'map/world/history': { args: History; result: null }
  }
  interface ProjectTasks {
    'map/world/open': { args: null; result: Sheet }
    'map/world/image': { args: WorldCell; result: ArrayBuffer }
    'map/world/load': { args: null; result: null }
    'map/world/plane': { args: Plane; result: ArrayBuffer }
    'map/world/paint': { args: Stroke; result: number }
    'map/world/save': { args: Save; result: SaveReport }
    'map/world/revert': { args: Revert; result: null }
    'map/world/reload': { args: Revision; result: null }
  }
}
