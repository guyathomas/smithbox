// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type ControlFx = { viewport: ViewportId, action: FxControl, };

export type DrawFx = { viewport: ViewportId, reload: boolean, };

export type FxControl = { "kind": "playing", value: boolean, } | { "kind": "restart" } | { "kind": "seek", time: number, } | { "kind": "terminate" } | { "kind": "external", id: number, value: number | null, } | { "kind": "frame", selected: boolean, };

export type FxPicture = { doc: DocId | null, effect: number | null, nodes: number, shapes: number, state: number, states: number, untyped: number, unmapped: Array<[string, number]>, missing: Array<string>, previewParams: Array<DocId>, };

export type FxStatus = { time: number, playing: boolean, external: Array<[number, number]>, state: number, finished: boolean, terminated: boolean, nodes: number, particles: number, volumes: number, cap: [number, number] | null, proxyMissing: boolean, markers: number, selected: boolean, stats: Stats, error: string | null, };

export type OpenFxViewport = { view: number, };

export type Stats = { active: number, missing: number, particles: number, billboards: number, segments: number, batches: number, screenEffects: boolean, models: number, lights: number, drawnLights: number, };

export type ViewportId = number;

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'fx/viewport/open': 'task',
  'fx/viewport/sync': 'task',
  'fx/viewport/control': 'edit',
  'fx/viewport/status': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'fx/viewport/control': { args: ControlFx; result: null }
    'fx/viewport/status': { args: ViewportId; result: FxStatus }
  }
  interface ProjectTasks {
    'fx/viewport/open': { args: OpenFxViewport; result: ViewportId }
    'fx/viewport/sync': { args: DrawFx; result: FxPicture }
  }
}
