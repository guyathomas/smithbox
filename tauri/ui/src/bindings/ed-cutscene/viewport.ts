// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type ActorState = "NoModel" | "ModelsOff" | "NoSkeleton" | { "Failed": string } | { "Loaded": { mapped: number, nodes: number, } };

export type Cast = { map: string, part: string, npcParam: number, charaInit: number | null, masks: number | null, };

export type Character = { id: number, event: number | null, name: string, model: string | null, bones: number | null, movable: boolean, cast: Cast | null, state: ActorState, player: boolean, };

export type Choose = { viewport: ViewportId, ticket: number, choice: CutsceneChoice, };

export type Collision = { name: string, groups: number, };

export type CutsceneChoice = { "kind": "Clothes", outfit: Dressing, } | { "kind": "Stand", collision: string | null, } | { "kind": "Pick", for_tool: Pick, request: number, active: boolean, } | { "kind": "Key", camera: number, frame: number, } | { "kind": "Frame" };

export type CutsceneOverlay = { ticket: number, frame: number, through: boolean, camera: string | null, subtitles: Array<string>, fade: [number, number, number, number] | null, effects: Stats | null, warning: string | null, };

export type CutscenePicture = { ticket: number, doc: DocId | null, cut: number | null, docs: Array<DocId>, scenery: Scenery | null, actors: Array<Character>, selectedActor: number | null, effects: number | null, audio: boolean, composite: boolean, outfit: Dressing, clothes: Array<NamedPart>, problems: Array<string>, picking: Pick | null, pickRequest: number, picked: Picked | null, };

/**
 * Preserve both tabs when a user switches between them. The six entries are in Slot::ALL order.
 */
export type Dressing = { row: number | null, individual: boolean, female: boolean, parts: [string | null, string | null, string | null, string | null, string | null, string | null], };

export type NamedPart = { name: string, alias: string, };

export type Pick = "Place" | "Actor";

export type Picked = { serial: number, pick: Pick, position: [number, number, number] | null, };

export type Pose = { viewport: ViewportId, ticket: number, cut: number, frame: number, playing: boolean, scale: number, };

export type Scenery = { map: string, parts: number, characters: number, standing: Standing, collisions: Array<Collision>, chosen: string | null, };

export type Standing = { 
/**
 * Collision under the camera, even while another is chosen.
 */
under: string | null, chosen: boolean, on: string | null, active: Array<number>, visible: number, hidden_cast: number, };

export type Stats = { active: number, missing: number, particles: number, billboards: number, segments: number, batches: number, screenEffects: boolean, models: number, lights: number, drawnLights: number, };

export type Sync = { viewport: ViewportId, reload: boolean, };

export type ViewportId = number;

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'cutscene/viewport/open': 'task',
  'cutscene/viewport/sync': 'task',
  'cutscene/viewport/finish': 'task',
  'cutscene/viewport/overlay': 'query',
  'cutscene/viewport/pose': 'edit',
  'cutscene/viewport/choose': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'cutscene/viewport/overlay': { args: ViewportId; result: CutsceneOverlay }
    'cutscene/viewport/pose': { args: Pose; result: null }
    'cutscene/viewport/choose': { args: Choose; result: null }
  }
  interface ProjectTasks {
    'cutscene/viewport/open': { args: number; result: ViewportId }
    'cutscene/viewport/sync': { args: Sync; result: CutscenePicture }
    'cutscene/viewport/finish': { args: ViewportId; result: null }
  }
}
