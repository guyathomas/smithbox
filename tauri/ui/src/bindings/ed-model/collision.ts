// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type Action = { "kind": "Display", display: Display, } | { "kind": "Select", pick: Pick | null, } | { "kind": "Assign", pick: Pick, material: number | null, } | { "kind": "Discard" } | { "kind": "Commit" } | { "kind": "Remap", from: number, to: number, layers: Array<Layer>, } | { "kind": "Source" } | { "kind": "Preview", options: MeshOptions, kinds: Array<Kind>, } | { "kind": "Create", options: MeshOptions, targets: Array<LayerTarget>, allowDynamic: boolean, };

export type BodyOption = { name: string | null, shape: string | null, motion: string | null, template: boolean, current: Kind, kinds: Array<Kind>, dynamic: boolean, };

export type Display = { layer: Layer, mode: Mode, materials: boolean, hidden: Array<number>, create: boolean, };

export type Face = { pick: Pick, material: number, original: number, key: number, center: [number, number, number], };

export type Hover = { position: [number, number, number], face: Face, vertices: number, mode: Mode, };

export type Kind = "CompressedMesh" | "Box" | "ConvexHull";

export type Layer = "High" | "Low";

export type LayerPage = { layer: Layer, name: string, path: string | null, dirty: boolean, exists: boolean, error: string | null, choices: Array<BodyOption>, bodies: number, triangles: number, vertices: number, moved: number, painted: number, counts: Array<Surface>, };

export type LayerTarget = { layer: Layer, body: number, shape: Kind, };

export type MeshOptions = { meshes: Array<number>, material: number, simplify: Reduce | null, };

export type Mode = "Off" | "Edit" | "Select" | "Pick" | "Paint";

export type Open = { view: number, id: DocId, layer: Layer, };

export type Page = { id: DocId, version: number, display: Display, layers: Array<LayerPage>, changed: boolean, selected: Face | null, meshes: Array<SourceMesh> | null, preview: Preview | null, };

export type Pick = { layer: Layer, body: number, triangle: number, };

export type Preview = { before: number, triangles: number, shapes: Array<ShapeHint>, };

export type Reduce = { target: number, error: number, locked: boolean, };

export type Report = { faces: number, template: string | null, };

export type Request = { view: number, version: number, action: Action, };

export type ShapeHint = { "kind": "Flat" } | { "kind": "Box", exact: boolean, dimensions: [number, number, number], } | { "kind": "TooMany", vertices: number, } | { "kind": "Hull", vertices: number, faces: number, };

export type SourceMesh = { material: string, parsed: number | null, triangles: number, };

export type Surface = { material: number, faces: number, color: [number, number, number], };

export type View = { view: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'model/collision/hide': 'edit',
  'model/collision/open': 'task',
  'model/collision/page': 'query',
  'model/collision/hover': 'query',
  'model/collision/action': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'model/collision/hide': { args: View; result: null }
    'model/collision/page': { args: View; result: Page | null }
    'model/collision/hover': { args: View; result: Hover | null }
  }
  interface ProjectTasks {
    'model/collision/open': { args: Open; result: null }
    'model/collision/action': { args: Request; result: Report }
  }
}
