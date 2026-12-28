// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

export type DrawModel = { viewport: ViewportId, reload: boolean, };

export type FrameModel = { viewport: ViewportId, selection: boolean, };

export type ModelLabel = { text: string, position: [number, number, number], selected: boolean, dummy: boolean, };

export type ModelPicture = { doc: DocId | null, meshes: number, triangles: number, characterParts: number, previewParams: Array<DocId>, labels: Array<ModelLabel>, labelScale: number, angles: [number, number, number], spinning: boolean, };

export type OpenModelViewport = { view: number, };

export type SetTurntable = { view: number, change: TurntableChange, };

export type ShowKinds = { viewport: ViewportId, shown: ViewportState, };

export type TurnModel = { view: number, 
/**
 * Degrees around the X, Y and Z axes.
 */
angles: [number, number, number], };

export type TurnView = { view: number, };

export type Turntable = { angles: [number, number, number], spin: boolean, speed: number, };

export type TurntableChange = { "kind": "axis", axis: number, degrees: number, } | { "kind": "quick", axis: number, } | { "kind": "spin", on: boolean, } | { "kind": "speed", speed: number, } | { "kind": "reset" };

export type ViewportId = number;

export type ViewportState = { meshes: boolean, collision: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'model/viewport/open': 'task',
  'model/viewport/sync': 'task',
  'model/viewport/frame': 'query',
  'model/viewport/pull': 'edit',
  'model/viewport/labels': 'query',
  'model/viewport/state': 'query',
  'model/viewport/show': 'query',
  'model/viewport/turntable': 'query',
  'model/viewport/rotate': 'edit',
  'model/viewport/set-turntable': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'model/viewport/frame': { args: FrameModel; result: null }
    'model/viewport/pull': { args: ViewportId; result: Changes | null }
    'model/viewport/labels': { args: ViewportId; result: Array<ModelLabel> }
    'model/viewport/state': { args: ViewportId; result: ViewportState }
    'model/viewport/show': { args: ShowKinds; result: null }
    'model/viewport/turntable': { args: TurnView; result: Turntable }
    'model/viewport/rotate': { args: TurnModel; result: null }
    'model/viewport/set-turntable': { args: SetTurntable; result: null }
  }
  interface ProjectTasks {
    'model/viewport/open': { args: OpenModelViewport; result: ViewportId }
    'model/viewport/sync': { args: DrawModel; result: ModelPicture }
  }
}
