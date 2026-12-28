// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type Action = { "kind": "Mode", mode: Mode, } | { "kind": "Create" } | { "kind": "Select", index: number, point: number | null, } | { "kind": "Place", position: [number, number, number], } | { "kind": "Move", position: [number, number, number], } | { "kind": "Finish" } | { "kind": "Set", row: Row, } | { "kind": "Frame" } | { "kind": "Pull", enabled: boolean, } | { "kind": "Split", at: number, } | { "kind": "Duplicate" } | { "kind": "Delete" } | { "kind": "DeletePoint" } | { "kind": "DeleteChain" } | { "kind": "Fix", issue: number, } | { "kind": "FixAll" };

export type File = { part: string, model: string, map: string, name: string, modified: boolean, entries: Array<Row> | null, issues: Array<Problem>, selected: number | null, picked: [string, number, number] | null, wire: string | null, params: boolean, };

export type Hover = { part: string, model: string, key: number | null, entry: number | null, wall: string | null, no_jump: boolean, position: [number, number, number], };

export type Kind = "Grapple" | "Hang" | "Hug";

export type Mode = "Off" | "Select" | "AddGrapple" | "DrawHang" | "DrawHug" | "Wall" | "NotWall" | "Remove" | "NoJump" | "AllowJump";

export type Page = { stamp: Stamp, mode: Mode, drawing: boolean, file: File | null, collisions: number, ready: number, surfaces: number, message: string | null, };

export type Problem = { kind: string, entry: number, detail: number, };

export type Request = { stamp: Stamp, action: Action, };

export type Row = { kind: Kind, a: [number, number, number], b: [number, number, number], pull: [number, number, number], pull_flag: number, group: number, variation: number, unknown: number, };

export type Stamp = { view: number, instance: number, revision: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/ledges/supported': 'query',
  'map/ledges/page': 'edit',
  'map/ledges/action': 'edit',
  'map/ledges/hide': 'edit',
  'map/ledges/hover': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/ledges/supported': { args: null; result: boolean }
    'map/ledges/page': { args: number; result: Page }
    'map/ledges/action': { args: Request; result: Page }
    'map/ledges/hide': { args: number; result: null }
    'map/ledges/hover': { args: number; result: Hover | null }
  }
}
