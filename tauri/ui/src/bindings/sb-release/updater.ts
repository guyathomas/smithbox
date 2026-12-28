// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type Check = { current: string, latest: string, file: string, status: Status, bytes: number, offer: Offer | null, };

export type Offer = { tag: string, asset: string, checksum: string, };

export type Request = { offer: Offer, prompt: string, };

export type Status = "Current" | "Unavailable" | "NoChecksum" | "Available";

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'release/check': 'task',
  'release/install': 'task',
} as const

declare module '$lib/api' {
  interface AppTasks {
    'release/check': { args: null; result: Check }
    'release/install': { args: Request; result: string | null }
  }
}
