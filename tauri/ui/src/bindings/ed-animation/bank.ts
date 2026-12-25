// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

/**
 * The objects and assets with clips, as far as `animation/assets/scan` found them.
 */
export type AnimatedAssets = { names: Array<string>, done: boolean, };

export type AnimatedKind = "Character" | "Asset";

export type AnimationClipEntry = { id: number, name: string, animation: number, binder: string, 
/**
 * It isn't in the anibnd yet.
 */
isNew: boolean, edited: boolean, unsaved: boolean, unexported: boolean, hasTimeAct: boolean, 
/**
 * Its time acts or behaviors play it.
 */
used: boolean, };

/**
 * What a clip is as it plays.
 */
export type AnimationClipInfo = { frames: number, 
/**
 * In seconds.
 */
duration: number, frameDuration: number, tracks: number, additive: boolean, rootMotion: boolean, 
/**
 * The keys of all layers.
 */
keys: number, };

export type AnimationClipName = { 
/**
 * `a000_003000`, or `a00_3000`.
 */
name: string, };

/**
 * The clips of the open character by animation ID.
 */
export type AnimationClips = { clips: Array<AnimationClipEntry>, version: number, };

export type AnimationExport = { binders: Array<string>, failures: Array<string>, warnings: Array<string>, };

/**
 * The open character. It changes with its document and with the `view-changed` events of the editor.
 */
export type AnimationState = { 
/**
 * Whether the clips of the game can be read at all.
 */
supported: boolean, 
/**
 * Whether the game has assets. The older ones have objects.
 */
usesAssets: boolean, open: OpenAnimationsState | null, 
/**
 * What a link or a click asked for. Open it with `animation/open`, and ask first when there is unsaved work.
 */
wanted: WantedAnimations | null, };

export type CopyAnimationClip = { clip: number, name: string, };

export type OfAnimationClip = { clip: number, };

export type OpenAnimations = { name: string, 
/**
 * Null to find out by the name.
 */
kind: AnimatedKind | null, 
/**
 * Drops unsaved work of the open character. Without it that is an error of the code `Conflict`.
 */
discard: boolean, 
/**
 * The clip to select, by its name or animation ID.
 */
clip: string | null, };

export type OpenAnimationsState = { doc: DocId, name: string, kind: AnimatedKind, 
/**
 * The character whose animations it plays, often itself.
 */
set: string, bones: number, binders: Array<string>, 
/**
 * Those that an export writes.
 */
unexportedBinders: Array<string>, 
/**
 * The clips that the next export takes out.
 */
deleted: Array<string>, unsaved: boolean, selected: number | null, version: number, };

export type SelectAnimationClip = { clip: number | null, };

export type WantedAnimations = { name: string, clip: string | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'animation/characters': 'query',
  'animation/assets': 'query',
  'animation/assets/scan': 'task',
  'animation/state': 'query',
  'animation/clips': 'query',
  'animation/open': 'task',
  'animation/export': 'task',
  'animation/clip/select': 'edit',
  'animation/clip/delete': 'edit',
  'animation/clip/revert': 'edit',
  'animation/clip/free-name': 'query',
  'animation/clip/name-problem': 'query',
  'animation/clip/duplicate': 'task',
  'animation/clip/rename': 'task',
  'animation/clip/info': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'animation/characters': { args: null; result: Array<string> }
    'animation/assets': { args: null; result: AnimatedAssets }
    'animation/state': { args: null; result: AnimationState }
    'animation/clips': { args: null; result: AnimationClips }
    'animation/clip/select': { args: SelectAnimationClip; result: null }
    'animation/clip/delete': { args: OfAnimationClip; result: number }
    'animation/clip/revert': { args: OfAnimationClip; result: number }
    'animation/clip/free-name': { args: OfAnimationClip; result: string | null }
    'animation/clip/name-problem': { args: AnimationClipName; result: string | null }
  }
  interface ProjectTasks {
    'animation/assets/scan': { args: null; result: null }
    'animation/open': { args: OpenAnimations; result: null }
    'animation/export': { args: null; result: AnimationExport }
    'animation/clip/duplicate': { args: CopyAnimationClip; result: number }
    'animation/clip/rename': { args: CopyAnimationClip; result: number }
    'animation/clip/info': { args: OfAnimationClip; result: AnimationClipInfo }
  }
}
