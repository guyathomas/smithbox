// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type Change = { variant: string, host: HostView, set: Set, shift: Shift, };

export type Create = { plan: Plan, materials: Array<string>, textures: Array<string>, copy_rows: boolean, swap_parts: boolean, };

export type EditTint = { host: HostView, variant: string, tint: Tint, values: Array<number>, };

export type Family = { layout: Layout, console: boolean, record: Record | null, children: Array<string>, };

export type HostEditor = "map" | "model";

export type HostView = { editor: HostEditor, view: number, };

export type Layout = "Aeg" | "Ac6Environment" | "Object";

export type Material = { name: string, shader: string | null, target: string | null, other_users: number | null, containers: Array<string>, material_textures: Array<string>, file: [number, DocId, number] | null, };

export type Parts = { doc: DocId, version: number, map: string, objects: Array<number>, };

export type Plan = { request: Request, layout: Layout, target: string, files: Array<[string, string]>, materials: Array<Material>, textures: Array<Texture>, rows: Array<Rows> | null, parts: Array<Parts>, warnings: Array<string>, };

export type Record = { Variant: string, Source: string, Created: string, Materials: { [key in string]: string }, Textures: { [key in string]: string }, TextureSources: { [key in string]: string }, Shifts: { [key in string]: Shift }, };

export type Report = { variant: string, written: Array<string>, materials: number, textures: number, };

export type Request = { source: string, group: number | null, target: string | null, view: number | null, };

export type Rows = { name: string, doc: DocId, version: number, count: number, };

export type Selected = { view: number, model: string | null, count: number, choices: Array<string>, original: string | null, parts: Array<Parts>, };

export type Set = { name: string, suffixes: Array<string>, applied: Shift | null, textures: Array<[string, string]>, };

export type Shift = { Hue: number, Saturation: number, Value: number, Suffixes: Array<string>, };

export type Switch = { selected: Selected, model: string, };

export type Texture = { name: string, target: string | null, own: boolean, in_model: boolean, sources: Array<string>, names: Array<string>, };

export type Tint = { material: string, file: number, doc: DocId, version: number, index: number, name: string, values: Array<number>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/variant/supported': 'query',
  'map/variant/selected': 'query',
  'map/variant/switch': 'edit',
  'map/variant/family': 'query',
  'map/variant/plan': 'task',
  'map/variant/create': 'task',
  'map/variant/tints': 'query',
  'map/variant/tint': 'edit',
  'map/variant/sets': 'task',
  'map/variant/shift': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/variant/supported': { args: null; result: boolean }
    'map/variant/selected': { args: number; result: Selected }
    'map/variant/switch': { args: Switch; result: null }
    'map/variant/family': { args: string; result: Family }
    'map/variant/tints': { args: string; result: Array<Tint> }
    'map/variant/tint': { args: EditTint; result: null }
  }
  interface ProjectTasks {
    'map/variant/plan': { args: Request; result: Plan }
    'map/variant/create': { args: Create; result: Report }
    'map/variant/sets': { args: string; result: Array<Set> }
    'map/variant/shift': { args: Change; result: null }
  }
}
