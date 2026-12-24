// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type AnimationClipEvent = { type: number, name: string | null, 
/**
 * In seconds.
 */
start: number, end: number, 
/**
 * It has no end, and `end` is what is shown for it.
 */
openEnded: boolean, };

/**
 * The events of a clip's time act.
 */
export type AnimationClipEvents = { 
/**
 * The clip that the time act has its events from.
 */
importedFrom: string | null, events: Array<AnimationClipEvent>, };

export type GravityProblem = "NoTimeAct" | "NotDisabled" | "PartlyDisabled";

/**
 * Whether gravity is off while a clip lifts the character. All frames are of the clip as it plays.
 */
export type GravityState = { problem: GravityProblem, 
/**
 * In metres.
 */
height: number, first: number, peak: number, 
/**
 * The frames at which events disable gravity, from and to.
 */
windows: Array<[number, number]>, 
/**
 * An event that disables gravity should go from frame 0 to this one.
 */
suggestedEnd: number | null, 
/**
 * The type of that event and the value of its first field.
 */
event: [number, number] | null, 
/**
 * The clip whose events it imports. Others may import them too, so an event shouldn't be added there.
 */
importedFrom: string | null, };

export type OfAnimationClip = { clip: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'animation/clip/events': 'query',
  'animation/clip/gravity': 'task',
  'animation/time-acts/refresh': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'animation/clip/events': { args: OfAnimationClip; result: AnimationClipEvents | null }
  }
  interface ProjectTasks {
    'animation/clip/gravity': { args: OfAnimationClip; result: GravityState | null }
    'animation/time-acts/refresh': { args: null; result: null }
  }
}
