// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type Opened = { viewport: ViewportId, 
/**
 * Name, driver and what it is reached through
 */
card: string, 
/**
 * What it can do that not every card can
 */
features: Array<string>, objects: number, triangles: number, 
/**
 * Of this program
 */
version: string, adapterType: string, debugBuild: boolean, };

export type Quality = { viewport: ViewportId, planes: boolean, scale: number, };

/**
 * Times are in milliseconds, the best of several. There are none if the card refuses a table
 */
export type TableSpeed = { textures: number, make: number | null, onePass: number | null, eightPasses: number | null, };

export type ViewportId = number;

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'frame-speed/open': 'query',
  'frame-speed/quality': 'query',
  'frame-speed/tables': 'query',
  'frame-speed/mixed': 'query',
  'frame-speed/save': 'query',
  'frame-speed/tell': 'query',
  'frame-speed/strict': 'query',
} as const

declare module '$lib/api' {
  interface AppCommands {
    'frame-speed/open': { args: null; result: Opened }
    'frame-speed/quality': { args: Quality; result: null }
    'frame-speed/tables': { args: null; result: Array<TableSpeed> }
    'frame-speed/mixed': { args: null; result: number | null }
    'frame-speed/save': { args: string; result: string }
    'frame-speed/tell': { args: string; result: null }
    'frame-speed/strict': { args: null; result: string | null }
  }
}
