// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type Apply = { view: number, instance: number, objects: Array<number>, visible: boolean | null, };

export type Candidate = { id: number, name: string, model: string, map: string, named: boolean, sparse: boolean, density: number, size: number, };

export type Change = { view: number, instance: number, objects: Array<number>, action: VariationAction, };

export type Configure = { view: number, instance: number, options: Preview, };

export type Editor = { view: number, action: EyeAction, };

export type EyeAction = { "Selection": Mode } | { "All": Mode } | { "Tag": { tag: string, visible: boolean, } } | "Focus" | "ClearFocus";

export type Game = { view: number, action: Presence, };

export type LoadedSite = { object: number, map: string, region: string, base: string | null, alias: string, variation: number, row: number, };

export type Mode = "Show" | "Hide" | "Flip";

export type Overview = { focused: Array<string>, dummy: boolean, edition: boolean, session: boolean, selected: number, hidden: number, total: number, };

export type Pattern = { view: number, pattern: number, };

export type Placed = { count: number, repeated: Array<string>, };

export type Presence = "Dummy" | "Normal" | "Present" | "Absent";

export type Preview = { enabled: boolean, slot: number | null, pattern: number | null, variations: { [key in string]: number }, };

export type PreviewInfo = { instance: number, options: Preview, random: boolean, maps: Array<Summary>, bases: Array<string>, selection: Array<number>, eligible: number, plus: boolean, };

export type Scan = { instance: number, unloaded: number, candidates: Array<Candidate>, };

export type Summary = { map: string, total: number, absent: number, variations: Array<Variation>, };

export type Variation = { value: number, parts: number, lots: number | null, };

export type VariationAction = { "Set": { value: number, plus: boolean, duplicate: boolean, } } | { "Split": { row: number, } };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/visibility/session-supported': 'query',
  'map/visibility/page': 'query',
  'map/visibility/editor': 'edit',
  'map/visibility/game': 'edit',
  'map/visibility/detail': 'query',
  'map/visibility/candidates': 'edit',
  'map/visibility/session': 'query',
  'map/visibility/preview': 'edit',
  'map/visibility/sites': 'query',
  'map/visibility/place': 'edit',
  'map/visibility/variation': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/visibility/session-supported': { args: null; result: boolean }
    'map/visibility/page': { args: number; result: Overview }
    'map/visibility/editor': { args: Editor; result: number }
    'map/visibility/game': { args: Game; result: boolean }
    'map/visibility/detail': { args: number; result: Scan }
    'map/visibility/candidates': { args: Apply; result: null }
    'map/visibility/session': { args: number; result: PreviewInfo }
    'map/visibility/preview': { args: Configure; result: null }
    'map/visibility/sites': { args: Pattern; result: Array<LoadedSite> }
    'map/visibility/place': { args: Pattern; result: Placed }
    'map/visibility/variation': { args: Change; result: boolean }
  }
}
