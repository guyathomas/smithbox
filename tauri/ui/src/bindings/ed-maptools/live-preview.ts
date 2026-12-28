// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type Action = "Play" | "Pause" | "Restart" | "Stop" | { "Speed": number };

export type Info = { object: number, name: string, effect: number, slot: number, dummy: number, row: number | null, };

export type Page = { supported: boolean, available: boolean, table: string | null, mode: Playback, speed: number, total: number, playing: number, particles: number, missing: number, unreadable: number, rows: Array<Info>, error: string | null, };

export type Playback = "Playing" | "Paused" | "Stopped";

export type Request = { view: number, action: Action, };

export type Scan = { view: number, viewport: ViewportId, reload: boolean, };

export type ViewportId = number;

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/effects/page': 'query',
  'map/effects/action': 'edit',
  'map/effects/refresh': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/effects/page': { args: number; result: Page }
    'map/effects/action': { args: Request; result: null }
  }
  interface ProjectTasks {
    'map/effects/refresh': { args: Scan; result: null }
  }
}
