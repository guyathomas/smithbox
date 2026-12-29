// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type ApplyScale = { request: CharacterScaleRequest, token: string, };

export type CharacterScaleModel = { doc: DocId, character: string, };

export type CharacterScalePreview = { token: string, source: string, character: string, animations: string, contents: Contents, files: Array<[string, string]>, hasParams: boolean, params: Stats, shared: Array<string>, notes: Array<string>, refusals: Array<string>, };

export type CharacterScaleRequest = { view: number, doc: DocId, 
/**
 * None means in place. A blank ID asks for the next free one.
 */
target: string | null, scale: number, scaleMass: boolean, models: boolean, skeleton: boolean, clips: boolean, behavior: boolean, timeActs: boolean, ragdoll: boolean, cloth: boolean, groups: Groups, };

export type CharacterScaleResult = { character: string, written: Array<string>, models: number, vertices: number, skeletonBones: number, clips: number, exact: number, worstClip: string | null, worstErrorRatio: number, behaviorFiles: number, behaviorValues: number, physicsFiles: number, physicsValues: number, clothFiles: number, clothValues: number, timeActFiles: number, timeActValues: number, warnings: Array<string>, params: Stats, paramsChanged: boolean, copyContainer: number | null, };

export type Contents = { models: number, clips: number, physics: number, cloth: number, behavior: number, timeActs: number, skeleton: boolean, };

export type Groups = { body: boolean, attacks: boolean, camera: boolean, spacing: boolean, };

export type Stats = { body: number, 
/**
 * The first eight NpcParam rows named in the in-place edit summary.
 */
bodyIds: Array<number>, attacks: number, attackForks: number, variationForks: number, 
/**
 * A shared variation can have several BehaviorParam rows.
 */
behaviorCopies: number, cameras: number, cameraForks: number, spacing: number, npcCopies: number, thinkCopies: number, notes: Array<string>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'model/character-scale/current': 'query',
  'model/character-scale/preview': 'task',
  'model/character-scale/apply': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'model/character-scale/current': { args: number; result: CharacterScaleModel | null }
  }
  interface ProjectTasks {
    'model/character-scale/preview': { args: CharacterScaleRequest; result: CharacterScalePreview }
    'model/character-scale/apply': { args: ApplyScale; result: CharacterScaleResult }
  }
}
