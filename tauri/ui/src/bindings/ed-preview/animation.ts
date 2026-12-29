// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type Action = { "kind": "pause", "value": boolean } | { "kind": "seek", "value": number } | { "kind": "speed", "value": number } | { "kind": "loop", "value": boolean } | { "kind": "rootMotion", "value": boolean } | { "kind": "stop" };

export type AnimationChoice = { id: number, name: string, unreadable?: boolean, };

export type AnimationStatus = { supported: boolean, target: number | null, model: string | null, active: Array<Playing>, };

export type Catalog = { source: string, animations: Array<AnimationChoice>, };

export type Control = { selected: Selected, action: Action, };

export type Play = { selected: Selected, index: number, hold: boolean, };

export type Playing = { target: number, model: string, index: number, animation: string, playing: boolean, looping: boolean, speed: number, rootMotion: boolean, time: number, duration: number, frame: number, };

export type Selected = { viewport: ViewportId, target: number, };

export type ViewportId = number;

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'preview/animation/status': 'query',
  'preview/animation/list': 'task',
  'preview/animation/play': 'task',
  'preview/animation/control': 'edit',
  'preview/animation/stop-all': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'preview/animation/status': { args: ViewportId; result: AnimationStatus }
    'preview/animation/control': { args: Control; result: null }
    'preview/animation/stop-all': { args: ViewportId; result: null }
  }
  interface ProjectTasks {
    'preview/animation/list': { args: Selected; result: Catalog | null }
    'preview/animation/play': { args: Play; result: null }
  }
}
