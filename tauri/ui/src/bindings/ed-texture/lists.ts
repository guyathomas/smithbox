// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

/**
 * A format that images can be imported as.
 */
export type ImportFormat = { 
/**
 * For the setting `TextureViewerImport_Format`.
 */
format: number, label: string, };

/**
 * The tabs over the list of containers.
 */
export type TextureCategory = "Characters" | "Objects" | "Assets" | "Parts" | "Map" | "Other" | "Menu" | "Particles" | "Fonts" | "Facegen" | "Items" | "Adhoc" | "Map_Textures" | "HD_Icons" | "Map_Tiles" | "TOS";

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'texture/files/categories': 'query',
  'texture/files/status-version': 'query',
  'texture/import/formats': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'texture/files/categories': { args: null; result: Array<TextureCategory> }
    'texture/files/status-version': { args: null; result: number }
    'texture/import/formats': { args: null; result: Array<ImportFormat> }
  }
}
