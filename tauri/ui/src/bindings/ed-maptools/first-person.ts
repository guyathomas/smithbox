// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type Action = { "kind": "Show" } | { "kind": "Refresh" } | { "kind": "Hide" } | { "kind": "Pick" } | { "kind": "Clear" } | { "kind": "FromCamera" } | { "kind": "FromSelection" } | { "kind": "Place", point: [number, number, number], } | { "kind": "Enter" } | { "kind": "Capture", serial: number, active: boolean, } | { "kind": "Exit" };

export type Info = { serial: number, hit_filter: number, ready: boolean, viewport: boolean, selection: boolean, picking: boolean, point: [number, number, number] | null, validity: Validity | null, walking: Walking | null, message: string | null, };

export type Request = { view: number, action: Action, };

export type Validity = "NoGround" | "NotWalkable" | "Blocked" | "Ready";

export type Walking = { captured: boolean, feet: [number, number, number], grounded: boolean, noclip: boolean, material: number | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/first-person/supported': 'query',
  'map/first-person/status': 'query',
  'map/first-person/action': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/first-person/supported': { args: null; result: boolean }
    'map/first-person/status': { args: number; result: Info }
    'map/first-person/action': { args: Request; result: Info }
  }
}
