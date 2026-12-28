// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type Action = { "kind": "Mode", mode: Mode, } | { "kind": "Create" } | { "kind": "Select", index: number, point: number | null, } | { "kind": "Place", position: [number, number, number], } | { "kind": "Move", position: [number, number, number], } | { "kind": "Finish" } | { "kind": "Set", row: Row, } | { "kind": "Frame" } | { "kind": "Pull", enabled: boolean, } | { "kind": "Split", at: number, } | { "kind": "Duplicate" } | { "kind": "Delete" } | { "kind": "DeletePoint" } | { "kind": "DeleteChain" } | { "kind": "Fix", issue: number, } | { "kind": "FixAll" };

export type FrameEntry = { view: number, id: DocId, revision: number, object: number, index: number, };

export type Hover = { entry: number | null, handle: number | null, target: [number, number, number] | null, };

export type Kind = "Grapple" | "Hang" | "Hug";

export type Mode = "Off" | "Select" | "AddGrapple" | "DrawHang" | "DrawHug";

export type Open = { view: number, id: DocId, };

export type Page = { stamp: Stamp, name: string, file: string, id: number | null, collision: string | null, editable: boolean, created: boolean, mode: Mode, drawing: boolean, first: boolean, entries: Array<Row>, selected: number | null, picked: [string, number, number] | null, wire: string | null, params: boolean, issues: Array<Problem>, message: string | null, };

export type Problem = { kind: string, entry: number, detail: number, };

export type Request = { stamp: Stamp, action: Action, };

export type Row = { kind: Kind, a: [number, number, number], b: [number, number, number], pull: [number, number, number], pull_flag: number, group: number, variation: number, unknown: number, };

export type Stamp = { view: number, id: DocId, revision: number, sequence: number, };

export type View = { view: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'model/edge/supported': 'query',
  'model/edge/page': 'edit',
  'model/edge/action': 'edit',
  'model/edge/frame-entry': 'edit',
  'model/edge/hover': 'query',
  'model/edge/hide': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'model/edge/supported': { args: null; result: boolean }
    'model/edge/page': { args: Open; result: Page }
    'model/edge/action': { args: Request; result: Page }
    'model/edge/frame-entry': { args: FrameEntry; result: null }
    'model/edge/hover': { args: View; result: Hover | null }
    'model/edge/hide': { args: View; result: null }
  }
}
