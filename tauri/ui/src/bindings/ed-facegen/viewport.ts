// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type Angle = "Front" | "ThreeQuarter" | "Profile" | "Back";

export type Control = { viewport: ViewportId, action: FaceCameraAction, };

/**
 * Preserve both tabs when a user switches between them. The six entries are in Slot::ALL order.
 */
export type Dressing = { row: number | null, individual: boolean, female: boolean, parts: [string | null, string | null, string | null, string | null, string | null, string | null], };

export type FaceCamera = { playing: boolean, speed: number, };

export type FaceCameraAction = { "kind": "FrameFace" } | { "kind": "FrameBody" } | { "kind": "Angle", angle: Angle, } | { "kind": "Spin", playing: boolean, } | { "kind": "Speed", speed: number, };

export type FacePicture = { selected: number | null, female: boolean, parts: Array<NamedPart>, choices: Dressing, docs: Array<DocId>, loaded: number, morphs: number, texture: boolean, warnings: Array<string>, };

export type NamedPart = { name: string, alias: string, };

export type SyncFace = { viewport: ViewportId, reload: boolean, };

export type ViewportId = number;

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'facegen/viewport/open': 'task',
  'facegen/viewport/sync': 'task',
  'facegen/viewport/camera': 'query',
  'facegen/viewport/control': 'edit',
  'facegen/viewport/dress': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'facegen/viewport/camera': { args: ViewportId; result: FaceCamera }
    'facegen/viewport/control': { args: Control; result: FaceCamera }
    'facegen/viewport/dress': { args: Dressing; result: null }
  }
  interface ProjectTasks {
    'facegen/viewport/open': { args: null; result: ViewportId }
    'facegen/viewport/sync': { args: SyncFace; result: FacePicture }
  }
}
