// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type Action = { "kind": "Display", display: Display, } | { "kind": "Refresh" } | { "kind": "Pick", ray: Cast, } | { "kind": "Material", material: number, } | { "kind": "Stroke", stroke: Stroke, } | { "kind": "ClearSelection" } | { "kind": "Frame", object: number, } | { "kind": "Merge", parts: Array<number>, } | { "kind": "Cleanup", cleanup: Cleanup, } | { "kind": "SetBox", cutter: Cutter, } | { "kind": "PlaceBox", ray: Cast | null, } | { "kind": "Subtract" } | { "kind": "Commit" } | { "kind": "Discard" };

export type Affected = { file: string, removed: number, cut: number, shared: number, };

export type Brush = "Raise" | "Lower" | "Smooth" | "Drag" | "Paint";

export type BrushOptions = { mode: Brush, step: number, radius: number, strength: number, link: boolean, distance: number, material: number, limit: number, };

export type Cast = { origin: [number, number, number], direction: [number, number, number], };

export type Catalog = { token: number, rows: Array<SourceMeshes>, };

export type Cleanup = { map: number, names: Array<string>, selected: number | null, };

export type CreateFile = { layer: Layer, name: string, exists: boolean, };

export type CreateOptions = { handoff: string | null, available: Array<Layer>, selected: Array<Source>, example: string, max: number, suggestion: string, armored: boolean, orb: [number, number, number] | null, };

export type CreatePreview = { token: number, model: string, files: Array<CreateFile>, overwrite: boolean, parts: number, vertices: number, before: number, triangles: number, };

export type CreateTarget = { view: number, map: DocId, };

export type Created = { object: number, model: string, files: Array<string>, saved: Array<string>, triangles: number, walls: Stats | null, };

export type CreationShape = { "kind": "Square", width: number, length: number, } | { "kind": "Triangle", size: number, } | { "kind": "Circle", radius: number, segments: number, } | { "kind": "SemiCircle", radius: number, segments: number, } | { "kind": "SelectedFlver", source: number, included: Array<Array<number>>, simplify: Reduce | null, } | { "kind": "UserDefined", version: number, };

export type Cutter = { position: [number, number, number] | null, angles: [number, number, number], size: [number, number, number], layers: Array<Layer>, gizmo: boolean, };

export type Display = { tab: Tab, layer: Layer, mode: Mode, overlay: boolean, opacity: number, hidden: Array<number>, };

export type Face = { object: number, part: string, map: number, file: string, layer: Layer, body: number, triangle: number, key: number, vertex: number, material: number, original: number, position: [number, number, number], corners: [[number, number, number], [number, number, number], [number, number, number]], channels: Array<number>, };

export type FallOptions = { direction: WallDirection, height: number, drop: number | null, filter: number, };

export type Finish = { view: number, version: number, token: number, overwrite: boolean, };

export type High = { map: number, object: number, part: string, model: string, file: string | null, shared: Array<string>, pending: boolean, };

export type Hover = { face: Face, vertices: number, files: number, linked: number, partner: string | null, };

export type Impact = { version: number, targets: Array<Affected>, blocked: Array<string>, };

export type Inventory = { unused: Array<string>, high: High | null, };

export type InventoryRequest = { view: number, map: DocId, handoff: number | null, };

/**
 * The kinds of collision of a map (`HavokCollisionType`).
 */
export type Layer = "High" | "Low" | "FallProtection";

export type Map = { id: number, name: string, selected: boolean, layers: Array<Layer>, };

export type Mode = "Off" | "Edit" | "Select" | "Pick" | "Paint" | "Subtract";

export type Page = { version: number, stale: boolean, unavailable: string | null, hkp: boolean, loose: boolean, layers: Array<Layer>, visible: Array<Layer>, maps: Array<Map>, display: Display, cutter: Cutter, pending: Array<Pending>, selected: Face | null, materials: Array<Surface>, warnings: Array<string>, loaded: number, };

export type Part = { object: number, name: string, model: string, };

export type Pending = { map: number, name: string, object: number | null, vertices: number, geometry: boolean, repainted: number, bodies: number, };

export type PreviewRequest = { target: CreateTarget, number: string, layers: Array<Layer>, shape: CreationShape, material: number, up: boolean, fall: FallOptions | null, };

export type Reduce = { target: number, error: number, locked: boolean, };

export type Request = { view: number, version: number, action: Action, };

export type Row = { layer: Layer, host: string, sources: number, prior: number, triangles: number, };

export type Scan = { view: number, map: number | null, };

export type Source = { object: number, name: string, model: string, piece: boolean, };

export type SourceMesh = { material: string, id: number | null, triangles: number, };

export type SourceMeshes = { source: Source, meshes: Array<SourceMesh>, warning: string | null, };

export type Stats = { outer: number, facing: number, kept: number, triangles: number, bodies: number, };

export type Stroke = { options: BrushOptions, rays: Array<Cast>, };

export type Summary = { parts: Array<Part>, layers: Array<Row>, problems: Array<string>, shared: number, };

export type Surface = { material: number, color: [number, number, number], count: number, };

export type Tab = "Edit" | "Material" | "Create" | "Subtract" | "Merge" | "Cleanup";

export type Thumbnail = { view: number, token: number, };

export type View = { view: number, };

export type WallDirection = "All" | "North" | "East" | "South" | "West";

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/collision/create-options': 'query',
  'map/collision/create-sources': 'task',
  'map/collision/create-preview': 'task',
  'map/collision/create-thumbnail': 'task',
  'map/collision/create': 'task',
  'map/collision/page': 'query',
  'map/collision/scan': 'query',
  'map/collision/merge': 'query',
  'map/collision/subtract': 'task',
  'map/collision/hover': 'query',
  'map/collision/action': 'task',
  'map/collision/hide': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/collision/create-options': { args: InventoryRequest; result: CreateOptions }
    'map/collision/page': { args: View; result: Page }
    'map/collision/scan': { args: Scan; result: Inventory }
    'map/collision/merge': { args: View; result: Summary }
    'map/collision/hover': { args: View; result: Hover | null }
    'map/collision/hide': { args: View; result: null }
  }
  interface ProjectTasks {
    'map/collision/create-sources': { args: CreateTarget; result: Catalog }
    'map/collision/create-preview': { args: PreviewRequest; result: CreatePreview }
    'map/collision/create-thumbnail': { args: Thumbnail; result: ArrayBuffer }
    'map/collision/create': { args: Finish; result: Created }
    'map/collision/subtract': { args: View; result: Impact }
    'map/collision/action': { args: Request; result: Array<string> }
  }
}
