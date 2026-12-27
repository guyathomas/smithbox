// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type ActOnAnimation = { viewport: ViewportId, action: AnimationAction, };

export type AnimationAction = { "kind": "Play", "value": number } | { "kind": "SetPlaying", "value": boolean } | { "kind": "Seek", "value": number } | { "kind": "SetLooping", "value": boolean } | { "kind": "SetSpeed", "value": number } | { "kind": "Stop" } | { "kind": "StopAll" };

/**
 * What the panel shows of the object it is about
 */
export type AnimationPanel = { state: AnimationPanelState, 
/**
 * Empty if there is no object
 */
model: string, 
/**
 * The model that the animations are of, if it is another one
 */
sharedFrom: string | null, playback: AnimationPlayback | null, 
/**
 * How many objects of the viewport wait for their model
 */
starting: number, playing: number, 
/**
 * How many stand still in an animation
 */
held: number, };

export type AnimationPanelState = "Nothing" | "Loading" | "Failed" | "Empty" | "Ready";

export type AnimationPlayback = { 
/**
 * Its number in the list. `None` if it was begun by something else.
 */
animation: number | null, 
/**
 * In seconds
 */
time: number, duration: number, frame: number, isPlaying: boolean, isLooping: boolean, speed: number, };

export type AnimationRow = { name: string, 
/**
 * It was tried, and can't be read
 */
isUnreadable: boolean, };

export type ViewportId = number;

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'viewport/animation': 'query',
  'viewport/animation/list': 'query',
  'viewport/animation/act': 'edit',
} as const

declare module '$lib/api' {
  interface AppCommands {
    'viewport/animation': { args: ViewportId; result: AnimationPanel }
    'viewport/animation/list': { args: ViewportId; result: Array<AnimationRow> }
    'viewport/animation/act': { args: ActOnAnimation; result: null }
  }
}
