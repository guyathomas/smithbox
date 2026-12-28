// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type Assignment = { changed: number, missing: Array<string>, };

export type Axis = "X" | "Y" | "Z";

export type Change = { view: number, action: Operation, };

export type Clear = { view: number, field: Reset, };

export type Operation = { "Translate": { axis: Axis, negative: boolean, } } | { "Rotate": { axis: Axis, negative: boolean, } } | "Fixed" | "Zero" | "Scramble" | "Pull";

export type Report = { total: number, snapped: number, limited: boolean, };

export type Reset = "Position" | "Rotation" | "Scale" | "DisplayGroups" | "DrawGroups" | "CollisionMask" | "EntityId" | "EntityGroupIds";

export type Snap = { view: number, preview: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/transform/change': 'edit',
  'map/transform/clear': 'edit',
  'map/transform/below': 'task',
  'map/transform/snap': 'task',
  'map/transform/hide': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/transform/change': { args: Change; result: boolean }
    'map/transform/clear': { args: Clear; result: boolean }
    'map/transform/hide': { args: number; result: null }
  }
  interface ProjectTasks {
    'map/transform/below': { args: number; result: Assignment }
    'map/transform/snap': { args: Snap; result: Report }
  }
}
