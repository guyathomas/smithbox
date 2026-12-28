// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type Action = { "kind": "Show", options: PointOptions, } | { "kind": "Place", on: boolean, } | { "kind": "Add" } | { "kind": "Select", index: number | null, } | { "kind": "Move", index: number, point: [number, number, number], } | { "kind": "Remove", index: number, } | { "kind": "Clear" };

export type Mode = "Line" | "Plane" | "Box";

export type Owner = "Collision" | "LightShell";

export type Page = { version: number, active: boolean, points: Array<[number, number, number]>, selected: number | null, placing: boolean, missed: boolean, problem: string | null, };

export type PointOptions = { mode: Mode, up: boolean, height: number, closed: boolean, flip: boolean, pointSize: number, preview: boolean, gizmo: boolean, spacing: number, };

export type PointTarget = { view: number, owner: Owner, };

export type Request = { target: PointTarget, version: number, action: Action, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/point-shape/page': 'query',
  'map/point-shape/action': 'edit',
  'map/point-shape/hide': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/point-shape/page': { args: PointTarget; result: Page | null }
    'map/point-shape/action': { args: Request; result: Page | null }
    'map/point-shape/hide': { args: PointTarget; result: null }
  }
}
