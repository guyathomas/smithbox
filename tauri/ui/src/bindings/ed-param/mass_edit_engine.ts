// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type MassEditFilter = { kind: MassEditFilterKind, 
/**
 * Empty for the filter that is used when the text starts with no other name.
 */
name: string, 
/**
 * What each argument is. The last one takes the rest of the text.
 */
args: Array<string>, text: string, forOthers: boolean, };

/**
 * What a filter is for, in the order of the parts of a command.
 */
export type MassEditFilterKind = "GivenRows" | "Vars" | "Params" | "Rows" | "Fields";

/**
 * What a script can be made of. The texts are in the user's language.
 */
export type MassEditHelp = { operations: Array<MassEditOperation>, filters: Array<MassEditFilter>, 
/**
 * The names of the other projects whose params are loaded. Without one, what is `forOthers` is of no use.
 */
others: Array<string>, 
/**
 * Whether there are rows for `clipboard`.
 */
hasCopies: boolean, 
/**
 * In the order they were made.
 */
variables: Array<MassEditVariable>, };

export type MassEditOperation = { kind: MassEditOperationKind, name: string, 
/**
 * What each argument is.
 */
args: Array<string>, text: string, forOthers: boolean, };

/**
 * What an operation is for.
 */
export type MassEditOperationKind = "Global" | "Row" | "Field" | "Variable" | "Argument";

export type MassEditOutcome = "Success" | "ParseError" | "OperationError";

/**
 * What a script did, or why it did nothing.
 */
export type MassEditResult = { outcome: MassEditOutcome, 
/**
 * For the user, with line breaks.
 */
text: string, 
/**
 * How many changes were made: of fields, and of rows that were added.
 */
changed: number, 
/**
 * The params that were changed, the one with the most changes first.
 */
params: Array<ParamStats>, };

/**
 * `selection` and `selected` are those of the view.
 */
export type MassEditScript = { view: number, script: string, };

export type MassEditVariable = { name: string, value: string, };

export type ParamStats = { param: string, 
/**
 * Rows with a changed field.
 */
rows: number, fields: number, 
/**
 * Rows that were pasted, new ones and those that replaced one with their ID.
 */
added: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'param/mass-edit/apply': 'edit',
  'param/mass-edit/preview': 'edit',
  'param/mass-edit/help': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'param/mass-edit/apply': { args: MassEditScript; result: MassEditResult }
    'param/mass-edit/preview': { args: MassEditScript; result: MassEditResult }
    'param/mass-edit/help': { args: null; result: MassEditHelp }
  }
}
