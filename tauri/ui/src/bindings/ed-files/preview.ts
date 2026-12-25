// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type FilePreview = { "kind": "Nothing" } | { "kind": "Message", text: string, } | { "kind": "Picture", about: string, } | { "kind": "Text", text: string, language: TextLanguage, } | { "kind": "Hex", text: string, };

export type OfFileView = { view: number, };

export type TextLanguage = "Plain" | "Lua" | "Html";

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'file/preview': 'task',
  'file/preview/picture': 'task',
} as const

declare module '$lib/api' {
  interface ProjectTasks {
    'file/preview': { args: OfFileView; result: FilePreview }
    'file/preview/picture': { args: OfFileView; result: ArrayBuffer }
  }
}
