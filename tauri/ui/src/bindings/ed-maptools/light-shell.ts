// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type ActiveMap = { id: DocId, name: string, alias: string, part: string | null, };

export type CreateShell = { target: ShellTarget, stem: string, version: number, };

export type Created = { view: number, map: DocId, object: number, model: string, };

export type Inspect = { view: number, created: Created | null, };

export type ShellOptions = { asset_map: string, number: string, digits: number, stem: string | null, model: string | null, used: boolean, template: Template | null, texture: string | null, };

export type ShellPage = { assets: boolean, needs_instance: boolean, loaded: Array<string>, active: ActiveMap | null, };

export type ShellResult = { path: string, template: Template, model: string, object: number, triangles: number, texture: Texture, };

export type ShellTarget = { view: number, map: DocId, number: string | null, };

export type Template = { map: string, stem: string, vanilla: boolean, };

export type Texture = "Kept" | "NoBinders" | "NoPattern" | { "Existing": string } | { "Added": { name: string, path: string, } } | { "NotSaved": { path: string, reason: string, } };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/light-shell/supported': 'query',
  'map/light-shell/page': 'query',
  'map/light-shell/select': 'edit',
  'map/light-shell/options': 'query',
  'map/light-shell/create': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/light-shell/supported': { args: null; result: boolean }
    'map/light-shell/page': { args: Inspect; result: ShellPage }
    'map/light-shell/select': { args: Created; result: null }
    'map/light-shell/options': { args: ShellTarget; result: ShellOptions }
  }
  interface ProjectTasks {
    'map/light-shell/create': { args: CreateShell; result: ShellResult }
  }
}
