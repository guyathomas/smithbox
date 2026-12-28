// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type PinAction = "Load" | "Delete" | "Overwrite";

export type PinGroup = { kind: PinKind, name: string, };

export type PinKind = "Params" | "Rows" | "Fields";

export type PinList = { kind: PinKind, };

export type PinPreview = { review: number, name: string, sections: Array<PinSection>, problem: string | null, };

export type PinRequest = { review: number, action: PinAction, };

export type PinSection = { param: string | null, pins: Array<string>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'param/pin-groups/list': 'task',
  'param/pin-groups/preview': 'task',
  'param/pin-groups/create': 'task',
  'param/pin-groups/confirm': 'task',
  'param/pin-groups/clear': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'param/pin-groups/clear': { args: PinList; result: null }
  }
  interface ProjectTasks {
    'param/pin-groups/list': { args: PinList; result: Array<string> }
    'param/pin-groups/preview': { args: PinGroup; result: PinPreview }
    'param/pin-groups/create': { args: PinGroup; result: number | null }
    'param/pin-groups/confirm': { args: PinRequest; result: null }
  }
}
