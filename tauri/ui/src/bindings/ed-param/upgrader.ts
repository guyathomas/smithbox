// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type GenerateDiff = { older: RegulationSource, newer: RegulationSource, };

export type GeneratedDiff = { 
/**
 * What was made, and where it is.
 */
text: string, 
/**
 * What the user should know about it.
 */
notes: Array<string>, };

/**
 * A copy of the game's regulation from before an update.
 */
export type KeptRegulation = { 
/**
 * Such as `11601000`.
 */
version: string, 
/**
 * Such as `1.16.0.1000`.
 */
text: string, };

/**
 * Where a regulation is taken from.
 */
export type RegulationSource = { "kind": "Game" } | { "kind": "Snapshot", version: string, } | { "kind": "File", path: string, };

/**
 * It changes with every task of `param/upgrade`, and with every change of a param.
 */
export type Upgrade = { 
/**
 * Whether the game's params can be upgraded. If not the rest is empty.
 */
isSupported: boolean, 
/**
 * Such as `1.16.0.1000`.
 */
projectVersion: string, gameVersion: string, isNeeded: boolean, check: UpgradeCheck | null, 
/**
 * The version that no diff leads to, when that was the end of the last check.
 */
missing: string | null, };

export type UpgradeCheck = { 
/**
 * The versions it goes through, from that of the project to that of the game.
 */
versions: Array<string>, conflicts: number, state: UpgradeCheckState, };

export type UpgradeCheckState = "Ready" | "Outdated" | "Applied";

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'param/upgrade': 'query',
  'param/upgrade/check': 'task',
  'param/upgrade/apply': 'task',
  'param/upgrade/snapshots': 'task',
  'param/upgrade/generate': 'task',
  'param/upgrade/folder': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'param/upgrade': { args: null; result: Upgrade }
  }
  interface ProjectTasks {
    'param/upgrade/check': { args: null; result: null }
    'param/upgrade/apply': { args: null; result: null }
    'param/upgrade/snapshots': { args: null; result: Array<KeptRegulation> }
    'param/upgrade/generate': { args: GenerateDiff; result: GeneratedDiff }
    'param/upgrade/folder': { args: null; result: string }
  }
}
