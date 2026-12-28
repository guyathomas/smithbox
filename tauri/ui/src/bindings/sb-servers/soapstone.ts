// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type SoapstoneStatus = { enabled: boolean, running: boolean, port: number, error: string | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'soapstone/status': 'query',
  'soapstone/enable': 'edit',
} as const

declare module '$lib/api' {
  interface AppCommands {
    'soapstone/status': { args: null; result: SoapstoneStatus }
    'soapstone/enable': { args: boolean; result: null }
  }
}
