// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type ParamCategoryAction = { "kind": "Save", key: string | null, name: string, params: Array<string>, position: ParamCategoryPosition, } | { "kind": "Delete", key: string, } | { "kind": "Restore" } | { "kind": "Import" };

export type ParamCategoryChange = { revision: string, action: ParamCategoryAction, };

export type ParamCategoryItem = { key: string, name: string, params: Array<string>, position: ParamCategoryPosition, custom: boolean, };

export type ParamCategoryList = { revision: string, language: string, items: Array<ParamCategoryItem>, params: Array<string>, legacy: Array<ParamCategoryItem>, legacyProblem: string | null, projectFiles: number, additions: boolean, overrides: boolean, display: boolean, };

export type ParamCategoryPosition = "Top" | "Normal" | "Bottom";

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'param/categories/load': 'task',
  'param/categories/change': 'task',
} as const

declare module '$lib/api' {
  interface ProjectTasks {
    'param/categories/load': { args: null; result: ParamCategoryList }
    'param/categories/change': { args: ParamCategoryChange; result: ParamCategoryList }
  }
}
