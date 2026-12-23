// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type McpGroup = { 
/**
 * In `Mcp_Tool_Groups`.
 */
key: string, nameKey: string, };

/**
 * What the settings page shows beside the settings `Mcp_…`. There is no event for it: ask again about once a second while
 * it is shown.
 */
export type McpStatus = { running: boolean, 
/**
 * Where clients connect to, or would if it was running.
 */
url: string, 
/**
 * Why it isn't running although it should.
 */
error: string | null, 
/**
 * The program for clients that start a command. `None` when it isn't there.
 */
bridge: string | null, 
/**
 * The groups whose tools exist, for the setting `Mcp_Tool_Groups`.
 */
groups: Array<McpGroup>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'mcp/status': 'query',
} as const

declare module '$lib/api' {
  interface AppCommands {
    'mcp/status': { args: null; result: McpStatus }
  }
}
