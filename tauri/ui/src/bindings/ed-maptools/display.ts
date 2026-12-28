// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type Action = { "kind": "Loader", mode: Mode, } | { "kind": "Edit", set: EditSet, } | { "kind": "Show", groups: Array<number>, } | { "kind": "ShowAll", enabled: boolean, } | { "kind": "Members", bit: number, display: boolean, } | { "kind": "Linked" } | { "kind": "Selection", replace: boolean, } | { "kind": "ViewFrom", connect: boolean, } | { "kind": "ClearScope" } | { "kind": "Copy", column: number, } | { "kind": "Set", column: number, bits: Array<number>, enabled: boolean, } | { "kind": "Preset", previous: List | null, op: Operation, } | { "kind": "Suggest", count: number, agreement: number, display: boolean, };

export type AutoRequest = { stamp: Stamp, map: DocId | null, settings: Settings, };

export type AutoResult = { counts: Counts, stale_connections: Array<string>, characters: number, alternate_ignored: number, changed: boolean, };

export type Column = { total: number, bits: Array<number>, };

export type Counts = { samplers: number, no_floor: number, groups: number, merged: number, grouped: number, unseen: number, new_collisions: number, borrowed: number, };

export type EditSet = "Main" | "Alternate" | "AlternateMask" | "StandingDraw" | "Backread" | "Navmesh" | "ConnectTarget";

export type List = { Presets: Array<Preset>, LastUsed: string, };

export type Mode = "Stored" | "Merged" | "Replaced" | "NoAlternate";

export type Neighbour = { name: string, draw: Suggestion | null, display: Suggestion | null, };

export type Operation = { "kind": "Store", name: string, } | { "kind": "Remove", name: string, } | { "kind": "Use", name: string, } | { "kind": "Last" };

export type Outcome = { changed: boolean, suggestions: Array<Neighbour>, };

export type Page = { stamp: Stamp, maps: Array<[DocId, string]>, sets: Array<EditSet>, mode: Mode, loader: boolean, shown: Array<number>, scope: Scope | null, drawn: Array<number>, ground: Array<number>, total: number, hidden: number, always: number, selected: Array<Selection>, edit: EditSet, columns: [Column, Column], };

export type Preset = { Name: string, Groups: Array<number>, };

export type Request = { view: number, stamp: Stamp | null, action: Action, };

export type Scope = { collision: string, connect: string | null, shown: Array<string>, extra: Array<string>, navmeshes: number, unplaced: number, };

export type Selection = { name: string, owner: string, inherited: boolean, users: number, visible: boolean, collision: boolean, connect: boolean, draw: Array<number>, display: Array<number>, };

export type Settings = { fill: boolean, include_neighbours: boolean, max_samples: number, eye_height: number, max_distance: number, alternate: boolean, };

export type Stamp = { view: number, instance: number, generation: number, maps: Array<[DocId, number]>, selection: Array<number>, };

export type Suggestion = { groups: Array<number>, count: number, near: number, far: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/display/page': 'query',
  'map/display/presets': 'query',
  'map/display/action': 'edit',
  'map/display/sync': 'edit',
  'map/display/auto': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/display/page': { args: number; result: Page }
    'map/display/presets': { args: null; result: List }
    'map/display/action': { args: Request; result: Outcome }
    'map/display/sync': { args: number; result: null }
  }
  interface ProjectTasks {
    'map/display/auto': { args: AutoRequest; result: AutoResult }
  }
}
