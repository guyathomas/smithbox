// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

/**
 * What a clip is as it plays, and what the operations would do to it.
 */
export type AnimationClipDetails = { 
/**
 * Another one after each step.
 */
version: number, frames: number, 
/**
 * In seconds.
 */
duration: number, frameDuration: number, tracks: number, additive: boolean, 
/**
 * Whether the root moves, by the clip itself or its keys.
 */
rootMotion: boolean, 
/**
 * Whether there is root motion to smooth.
 */
rootFrames: boolean, 
/**
 * The keys of all layers.
 */
keys: number, 
/**
 * The bones with keys.
 */
keyBones: number, layers: number, activeLayer: string, 
/**
 * The most that a bone turns from one frame to the next, in degrees. At a speed at which that gets above 180, it turns the
 * other way round.
 */
largestStep: number, 
/**
 * The bones whose motion is lost when the clip is mirrored.
 */
unpaired: Array<string>, };

/**
 * Where the page goes for a clip.
 */
export type AnimationClipLinks = { register: string, 
/**
 * Why the Behavior Editor can't add the clip.
 */
registerRefusal: string | null, 
/**
 * Null without an entry in the time act.
 */
timeAct: string | null, 
/**
 * How the clip gets one. Null when it has one, and when it isn't new.
 */
makeEntry: MakeTimeActEntry | null, 
/**
 * The time acts could be read.
 */
knowsTimeActs: boolean, };

/**
 * What the page shows about the clips beside their list.
 */
export type AnimationClipsState = { count: number, 
/**
 * Those that were picked together: none, or at least two.
 */
batch: Array<number>, 
/**
 * Whether the time acts or the behaviors could be read. Otherwise every clip counts as used.
 */
knowsUse: boolean, selected: SelectedAnimationClip | null, };

/**
 * A clip with something that the user should know before it is written.
 */
export type AnimationExportWarning = { clip: number, name: string, warnings: Array<string>, };

export type AppendAnimationClip = { clip: number, with: number, };

/**
 * Frames are those of the clip as it plays, from 0.
 */
export type ClipOperation = { "kind": "Trim", first: number, last: number, } | { "kind": "Retime", frames: number, } | { "kind": "Reverse" } | { "kind": "Mirror" } | { "kind": "Append", with: number, blend: number, } | { "kind": "RetimeRange", first: number, last: number, length: number, } | { "kind": "RemoveFrames", first: number, last: number, } | { "kind": "HoldFrame", at: number, count: number, } | { "kind": "Smooth", first: number, last: number, radius: number, root: boolean, 
/**
 * Null for all.
 */
bones: Array<number> | null, };

export type DismissWantedAnimations = { name: string, };

/**
 * The entry of the clip that this one was made from is copied.
 */
export type MakeTimeActEntry = { link: string, template: string, templateHasEntry: boolean, };

export type OfAnimationClip = { clip: number, };

export type OpenAnimationCategories = { open: boolean, };

export type OpenAnimationCategory = { row: number, open: boolean, };

export type OperateOnClip = { clip: number, operation: ClipOperation, };

/**
 * The events of a clip still have the old timing.
 */
export type RetimeOffer = { text: string, 
/**
 * The frames that move, when it isn't the same everywhere.
 */
tip: string | null, 
/**
 * Where the page goes to do it.
 */
link: string, 
/**
 * Why it can't be done.
 */
refusal: string | null, };

export type SelectedAnimationClip = { id: number, name: string, binder: string, 
/**
 * How far the work on it is, as a text.
 */
state: string, isNew: boolean, 
/**
 * There is work on it, saved or not.
 */
edited: boolean, hasTimeAct: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'animation/model-row': 'query',
  'animation/clips/state': 'query',
  'animation/wanted/dismiss': 'edit',
  'animation/category/open': 'edit',
  'animation/category/open-all': 'edit',
  'animation/clip/details': 'task',
  'animation/clip/append-problem': 'task',
  'animation/clip/operate': 'task',
  'animation/clip/retime': 'query',
  'animation/clip/retime/dismiss': 'edit',
  'animation/clip/links': 'query',
  'animation/export/check': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'animation/model-row': { args: null; result: number | null }
    'animation/clips/state': { args: null; result: AnimationClipsState | null }
    'animation/wanted/dismiss': { args: DismissWantedAnimations; result: null }
    'animation/category/open': { args: OpenAnimationCategory; result: null }
    'animation/category/open-all': { args: OpenAnimationCategories; result: null }
    'animation/clip/retime': { args: OfAnimationClip; result: RetimeOffer | null }
    'animation/clip/retime/dismiss': { args: OfAnimationClip; result: null }
    'animation/clip/links': { args: OfAnimationClip; result: AnimationClipLinks }
  }
  interface ProjectTasks {
    'animation/clip/details': { args: OfAnimationClip; result: AnimationClipDetails }
    'animation/clip/append-problem': { args: AppendAnimationClip; result: string | null }
    'animation/clip/operate': { args: OperateOnClip; result: null }
    'animation/export/check': { args: null; result: Array<AnimationExportWarning> }
  }
}
