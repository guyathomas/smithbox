// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type BakedCombo = { "kind": "Replace", name: string, version: number, } | { "kind": "Added", animation: number, };

export type Behavior = { source: string, path: string, layers: Array<BehaviorLayer>, variables: Array<[string, number]>, modified: boolean, };

export type BehaviorLayer = { label: string, animation: string, weight: number, under: boolean, masked: boolean, loaded: boolean, };

export type Caption = { id: number, text: string, };

export type Choose = { viewport: ViewportId, choice: TaeChoice, };

export type ComboAction = { "kind": "Up", index: number, } | { "kind": "Down", index: number, } | { "kind": "Remove", index: number, } | { "kind": "Clear" } | { "kind": "Set", index: number, start: number, end: number, cancel: number, } | { "kind": "Early", enabled: boolean, } | { "kind": "Loop", enabled: boolean, };

export type ComboAdd = { view: number, animation: number, };

export type ComboAdvance = { viewport: ViewportId, ticket: number, };

export type ComboBake = { id: ComboId, number: string, replace: number | null, };

/**
 * The active clip's cancel time and any lead over the normal opening,
 * expressed in the timeline's thirty-frame units.
 */
export type ComboCut = { frame: number, earlier: number | null, };

export type ComboEdit = { id: ComboId, action: ComboAction, };

export type ComboId = { view: number, source: number, revision: number, };

export type ComboPage = { id: ComboId, selected: number | null, steps: Array<ComboStep>, early: boolean, looping: boolean, target: [string, string] | null, };

export type ComboStart = { id: ComboId, index: number, };

export type ComboStep = { animation: number | null, name: string, alias: string, start: number, end: number, cancel: number, cut: Cut, choices: Array<[number, string]>, };

export type Control = { viewport: ViewportId, animation: number | null, action: TaeAction, };

export type Cut = { normal: number | null, early: number | null, };

/**
 * Preserve both tabs when a user switches between them. The six entries are in Slot::ALL order.
 */
export type Dressing = { row: number | null, individual: boolean, female: boolean, parts: [string | null, string | null, string | null, string | null, string | null, string | null], };

export type MaskChoice = { index: number, id: number, };

export type MaskRow = { choice: MaskChoice, name: string, };

export type MaskRows = { "kind": "unsupported" } | { "kind": "missing" } | { "kind": "rows", "rows": Array<MaskRow> };

export type MediaStatus = { sounds: number, missingSounds: number, rumbling: number, cues: number, running: number, missing: number, particles: number, loading: boolean, magicCues: number, magicRunning: number, magicMissing: number, duration: number, tracks: number, damage: number, warnings: number, };

export type Model = { id: number, name: string, };

export type NamedPart = { name: string, alias: string, };

export type Open = { view: number, };

export type RigLabel = { position: [number, number, number], text: string, selected: boolean, dummy: boolean, };

export type Sync = { viewport: ViewportId, reload: boolean, };

export type TaeAction = { "kind": "Play", playing: boolean, } | { "kind": "Silence" } | { "kind": "Stop" } | { "kind": "Loop", enabled: boolean, } | { "kind": "Speed", value: number, } | { "kind": "Seek", seconds: number, } | { "kind": "Step", frames: number, } | { "kind": "State", id: number, enabled: boolean, } | { "kind": "EnableStates" } | { "kind": "Meshes", visible: boolean, } | { "kind": "Frame" };

export type TaeChoice = { "kind": "Variable", name: string, value: number, } | { "kind": "ResetVariables" } | { "kind": "Clothes", outfit: Dressing, } | { "kind": "Mask", row: MaskChoice | null, } | { "kind": "Model", source: number | null, };

export type TaePicture = { spellParam: string | null, magicStatus: string, effectsAvailable: boolean, soundsAvailable: boolean, status: TaeStatus, source: number | null, docs: Array<DocId>, model: string | null, overrideId: number | null, outfit: Dressing, mask: MaskChoice | null, parts: Array<NamedPart>, animation: string | null, composite: boolean, states: Array<[number, string]>, captions: Array<Caption>, behavior: Behavior | null, hasClip: boolean, loaded: boolean, warning: string | null, };

export type TaeStatus = { combo: number | null, comboCut?: ComboCut, next: number | null, media: MediaStatus, animation: number | null, time: number, duration: number, frameDuration: number, playing: boolean, pending: boolean, looping: boolean, speed: number, rate: number, speedEvent: number | null, disabled: Array<number>, style: number, turn: number, turning: boolean, opacity: number, blend: number, overlays: number, meshes: boolean, markers: number, labels: Array<RigLabel>, error: string | null, };

export type ViewportId = number;

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'tae/combo/page': 'query',
  'tae/combo/add': 'edit',
  'tae/combo/edit': 'edit',
  'tae/combo/start': 'edit',
  'tae/combo/stop': 'edit',
  'tae/combo/advance': 'edit',
  'tae/combo/name': 'query',
  'tae/combo/bake': 'task',
  'tae/viewport/open': 'task',
  'tae/viewport/sync': 'task',
  'tae/viewport/status': 'query',
  'tae/viewport/control': 'edit',
  'tae/viewport/choose': 'edit',
  'tae/viewport/models': 'query',
  'tae/viewport/materials': 'query',
  'tae/viewport/spells': 'query',
  'tae/viewport/masks': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'tae/combo/page': { args: Open; result: ComboPage | null }
    'tae/combo/add': { args: ComboAdd; result: null }
    'tae/combo/edit': { args: ComboEdit; result: null }
    'tae/combo/start': { args: ComboStart; result: null }
    'tae/combo/stop': { args: ComboId; result: null }
    'tae/combo/advance': { args: ComboAdvance; result: null }
    'tae/combo/name': { args: ComboBake; result: string }
    'tae/viewport/status': { args: ViewportId; result: TaeStatus }
    'tae/viewport/control': { args: Control; result: TaeStatus }
    'tae/viewport/choose': { args: Choose; result: null }
    'tae/viewport/models': { args: null; result: Array<Model> }
    'tae/viewport/materials': { args: null; result: Array<[number, string]> }
    'tae/viewport/spells': { args: null; result: Array<[number, string]> }
    'tae/viewport/masks': { args: ViewportId; result: MaskRows }
  }
  interface ProjectTasks {
    'tae/combo/bake': { args: ComboBake; result: BakedCombo }
    'tae/viewport/open': { args: Open; result: ViewportId }
    'tae/viewport/sync': { args: Sync; result: TaePicture }
  }
}
