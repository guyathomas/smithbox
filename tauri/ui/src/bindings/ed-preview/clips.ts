// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type CameraMode = "Idle" | "Recording" | "Playing" | "Saving" | "Unsaved";

export type CameraStatus = { mode: CameraMode, name: string, seconds: number, samples: number, };

/**
 * A name can be reused after a clip is removed, so a command also identifies the version it saw.
 */
export type ClipFile = { key: string, revision: string, };

export type ClipInfo = { file: ClipFile, name: string, mapId: string, created: string, duration: number, samples: number, captureRate: number, smoothedSeconds: number, };

export type PlayClip = { viewport: ViewportId, file: ClipFile, };

export type RenameClip = { file: ClipFile, name: string, };

export type ViewportId = number;

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'preview/clips/status': 'query',
  'preview/clips/start': 'edit',
  'preview/clips/stop': 'task',
  'preview/clips/play': 'task',
  'preview/clips/list': 'task',
  'preview/clips/rename': 'task',
  'preview/clips/remove': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'preview/clips/status': { args: ViewportId; result: CameraStatus }
    'preview/clips/start': { args: ViewportId; result: null }
  }
  interface ProjectTasks {
    'preview/clips/stop': { args: ViewportId; result: ClipInfo | null }
    'preview/clips/play': { args: PlayClip; result: boolean }
    'preview/clips/list': { args: null; result: Array<ClipInfo> }
    'preview/clips/rename': { args: RenameClip; result: ClipInfo }
    'preview/clips/remove': { args: ClipFile; result: null }
  }
}
