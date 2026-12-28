// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type Action = { "Patrol": boolean | null } | { "Toggle": Sense } | "Clear";

export type DistanceLabel = { position: [number, number, number], distance: number, };

export type Endpoint = "Start" | "End";

export type Measurement = { view: number, instance: number, version: number, action: RulerAction, };

export type Page = { ruler: DistanceLabel | null, patrol: boolean | null, radii: Radii | null, spheres: number, tiles: boolean, };

export type Radii = { sight: Range | null, listen: Range | null, smell: Range | null, };

export type Range = { min: number, max: number, usable: number, shown: boolean, };

export type Request = { view: number, action: Action, };

export type Ruler = { instance: number, version: number, active: boolean, start: [number, number, number] | null, end: [number, number, number] | null, placing: Endpoint | null, selected: Endpoint | null, missed: boolean, selection: boolean, };

export type RulerAction = "Measure" | { "Place": Endpoint } | "Cancel" | "Clear" | { "Set": [Endpoint, [number, number, number]] } | { "FromSelection": Endpoint } | { "Gizmo": Endpoint } | "Show";

export type Sense = "Sight" | "Listen" | "Smell";

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/ruler/page': 'query',
  'map/ruler/change': 'edit',
  'map/overlays/page': 'query',
  'map/overlays/quick': 'query',
  'map/overlays/compass': 'query',
  'map/overlays/action': 'edit',
  'map/overlays/draw': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/ruler/page': { args: number; result: Ruler }
    'map/ruler/change': { args: Measurement; result: null }
    'map/overlays/page': { args: number; result: Page }
    'map/overlays/quick': { args: number; result: Array<[string, string]> }
    'map/overlays/compass': { args: null; result: ArrayBuffer }
    'map/overlays/action': { args: Request; result: null }
    'map/overlays/draw': { args: number; result: null }
  }
}
