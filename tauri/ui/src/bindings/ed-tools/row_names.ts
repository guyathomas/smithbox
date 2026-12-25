// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type GenerateNames = { view: number, scope: RowNameScope, options: RowNameOptions, 
/**
 * Otherwise the names are only shown.
 */
apply: boolean, };

/**
 * How many names were found, or given.
 */
export type GeneratedNames = { names: number, 
/**
 * In how many params.
 */
params: number, };

/**
 * Where names may come from and how they are written.
 */
export type RowNameOptions = { 
/**
 * Some params have a rule of their own instead of the other sources.
 */
paramRules: boolean, rowText: boolean, animations: boolean, incoming: boolean, textRefs: boolean, paramRefs: boolean, aliases: boolean, 
/**
 * Rows with a name keep it.
 */
onlyUnnamed: boolean, 
/**
 * A name that was generated can name the rows that are linked to its row.
 */
chain: boolean, 
/**
 * The rows that lead to a row are asked before those that it leads to.
 */
preferIncoming: boolean, 
/**
 * The name has behind it where it is from.
 */
sourceLabel: boolean, animationId: boolean, 
/**
 * Item lots begin with the name of their map.
 */
itemLotMap: boolean, };

/**
 * The rows to name.
 */
export type RowNameScope = "SelectedRows" | "SelectedParam" | "AllParams";

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'param/names/generate': 'task',
  'param/names/generated': 'query',
  'param/names/apply-generated': 'edit',
  'param/names/clear-generated': 'edit',
  'param/names/reread-animations': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'param/names/generated': { args: null; result: GeneratedNames | null }
    'param/names/apply-generated': { args: null; result: GeneratedNames }
    'param/names/clear-generated': { args: null; result: null }
    'param/names/reread-animations': { args: null; result: null }
  }
  interface ProjectTasks {
    'param/names/generate': { args: GenerateNames; result: GeneratedNames }
  }
}
