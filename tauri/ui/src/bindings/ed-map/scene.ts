// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type Action = { "Enabled": boolean } | { "Height": number } | { "Cross": boolean } | "Camera";

/**
 * A small summary captured with the frame. Reading a status panel must never
 * wait for a resource task or attempt another archive read.
 */
export type Details = { map: string | null, maps: Array<string>, files: Array<string>, candidates: Array<string>, filesByMap: Array<[string, string]>, weathers: Array<[number, string]>, drawRows: Array<Array<[number, string]>>, mostUsed: [number, number, number, number, number], volumes: Array<number>, median: number | null, volume: number | null, bakes: [number, number, number] | null, };

export type DrawMap = { viewport: ViewportId, reload: boolean, };

export type EffectSetting = { key: string, source: string | null, values: Array<string>, reference: [number, number] | null, missing: Array<number>, };

export type FrameMap = { viewport: ViewportId, scope: FrameScope, };

export type FrameScope = "All" | "Active" | "Selection";

export type IconRequest = { viewport: ViewportId, scale: number, };

export type InspectLighting = { viewport: ViewportId, map: string, };

export type LookAsViewport = { viewport: ViewportId, other: ViewportId, view: PresetView, };

export type MapLabel = { text: string, position: [number, number, number], selected: boolean, };

export type MapPicture = { docs: Array<DocId>, active: string | null, alias?: string, maps: number, objects: number, visible: number, meshes: number, labels: Array<MapLabel>, regions: Array<RegionFilter>, };

export type Meter = { ev: number, target: number, meanLog: number, settled: boolean, };

export type OpenMapViewport = { view: number, };

export type Page = { game: string, editor: string, details: Details, supported: boolean, hasTimes: boolean, hasProbes: boolean, hasDol: boolean, file: string | null, collisionFile: string | null, chain: Array<string>, channels: Array<[string, string, string]>, sources: Array<[string, string, string]>, volumeCount: number, autoExposure: number | null, inRange: number, shaded: number, perPart: number, partCount: number, drawSelected: [number, number, number, number, number] | null, effects: Array<EffectSetting>, cascades: Array<number>, rain: [[number, number], number] | null, };

export type Plane = { enabled: boolean, height: number, cross: boolean, };

export type Poses = { viewport: ViewportId, scope: Scope, hold: boolean, };

/**
 * A view along an axis of the world. C#: `ViewportPresetView`.
 */
export type PresetView = "Top" | "Bottom" | "Front" | "Back" | "Right" | "Left";

export type RegionFilter = { name: string, count: number, shown: boolean, };

export type RegionIcon = { id: number, name: string, x: number, y: number, };

export type Scope = "Characters" | "Assets" | "Both";

export type ShowRegion = { viewport: ViewportId, name: string | null, shown: boolean, };

export type Slice = { view: number, action: Action, };

export type ViewportId = number;

export type Volume = { plane: Plane, range: [number, number] | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/viewport/rendering': 'query',
  'map/viewport/inspect-lighting': 'task',
  'map/viewport/meter': 'query',
  'map/viewport/open': 'task',
  'map/viewport/sync': 'task',
  'map/viewport/poses': 'task',
  'map/viewport/focus': 'edit',
  'map/viewport/look-as': 'query',
  'map/viewport/frame': 'query',
  'map/viewport/region': 'edit',
  'map/viewport/icons': 'query',
  'map/viewport/volume': 'query',
  'map/viewport/slice': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/viewport/rendering': { args: ViewportId; result: Page }
    'map/viewport/meter': { args: ViewportId; result: Meter | null }
    'map/viewport/focus': { args: ViewportId; result: null }
    'map/viewport/look-as': { args: LookAsViewport; result: null }
    'map/viewport/frame': { args: FrameMap; result: null }
    'map/viewport/region': { args: ShowRegion; result: null }
    'map/viewport/icons': { args: IconRequest; result: Array<RegionIcon> }
    'map/viewport/volume': { args: number; result: Volume | null }
    'map/viewport/slice': { args: Slice; result: null }
  }
  interface ProjectTasks {
    'map/viewport/inspect-lighting': { args: InspectLighting; result: Page | null }
    'map/viewport/open': { args: OpenMapViewport; result: ViewportId }
    'map/viewport/sync': { args: DrawMap; result: MapPicture }
    'map/viewport/poses': { args: Poses; result: number }
  }
}
