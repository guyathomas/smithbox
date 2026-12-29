// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

/**
 * Preserve both tabs when a user switches between them. The six entries are in Slot::ALL order.
 */
export type Dressing = { row: number | null, individual: boolean, female: boolean, parts: [string | null, string | null, string | null, string | null, string | null, string | null], };

export type InitRow = { id: number, name: string, };

export type MaskChoice = { index: number, id: number, };

export type MaskRow = { choice: MaskChoice, name: string, };

export type MaskRows = { "kind": "unsupported" } | { "kind": "missing" } | { "kind": "rows", "rows": Array<MaskRow> };

export type NamedPart = { name: string, alias: string, };

export type WardrobeOptions = { rows: Array<InitRow> | null, slots: [Array<NamedPart>, Array<NamedPart>, Array<NamedPart>, Array<NamedPart>, Array<NamedPart>, Array<NamedPart>], };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'preview/wardrobe/options': 'query',
  'preview/wardrobe/appearance': 'query',
  'preview/wardrobe/masks': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'preview/wardrobe/options': { args: null; result: WardrobeOptions }
    'preview/wardrobe/appearance': { args: Dressing; result: Array<NamedPart> }
    'preview/wardrobe/masks': { args: string; result: MaskRows }
  }
}
