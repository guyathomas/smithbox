// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type DeveloperConsumption = { bytes: number, count: number, names: Array<string>, };

export type DeveloperGeneration = { kind: DeveloperGenerator, source: string, destination: DeveloperOutput, };

export type DeveloperGenerator = "FileDictionary" | "Uxm" | "ParamdefXml" | "Layout" | "DlcLayout";

export type DeveloperIssue = { name: string, detail: string, bytes: [number, number] | null, };

export type DeveloperKitAction = "Validate" | "SpeedTree" | "Grass" | "Edge" | "Havok" | "StripTrees" | "StripGrass";

export type DeveloperKitExport = { game: ProjectType, revision: number, kind: DeveloperKitAction, destination: DeveloperOutput, };

export type DeveloperMaterials = { groups: boolean, filter: string, destination: DeveloperOutput, };

export type DeveloperOutput = { folder: string, overwrite: boolean, };

export type DeveloperPage = { meshes: number, textures: number, limit: number, };

export type DeveloperParams = { names: Array<string>, selected: string | null, };

export type DeveloperReport = { checked: number, changed: number, outputs: Array<string>, clipboard: string | null, issues: Array<DeveloperIssue>, };

export type DeveloperResources = { meshes: DeveloperConsumption, textures: DeveloperConsumption, active: boolean, loading: boolean, current: string | null, session: string | null, reserved: number, peak: number, };

export type DeveloperSource = { game: ProjectType, key: string, entries: number | null, stale: boolean, };

export type DeveloperSources = { revision: number, sources: Array<DeveloperSource>, };

export type DeveloperValidation = { kind: DeveloperValidator, copies: boolean, };

export type DeveloperValidator = "Msb" | "Btl" | "Nva" | "Gparam" | "Definitions" | "SelectedPadding" | "AllPadding";

export type DeveloperWiki = { param: string | null, };

/**
 * The game of a project. In files and on the page it is the number the C# program uses.
 */
export type ProjectType = number;

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'developer/generate': 'task',
  'developer/params': 'query',
  'developer/wiki': 'query',
  'developer/validate': 'task',
  'developer/materials': 'task',
  'developer/resources': 'query',
  'developer/resources/clear': 'edit',
  'developer/kit': 'query',
  'developer/kit/open': 'task',
  'developer/kit/close': 'edit',
  'developer/kit/export': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'developer/params': { args: null; result: DeveloperParams }
    'developer/wiki': { args: DeveloperWiki; result: string }
    'developer/resources': { args: DeveloperPage; result: DeveloperResources }
    'developer/resources/clear': { args: null; result: null }
  }
  interface ProjectTasks {
    'developer/validate': { args: DeveloperValidation; result: DeveloperReport }
    'developer/materials': { args: DeveloperMaterials; result: DeveloperReport }
  }
  interface AppCommands {
    'developer/kit': { args: null; result: DeveloperSources }
    'developer/kit/close': { args: null; result: null }
  }
  interface AppTasks {
    'developer/generate': { args: DeveloperGeneration; result: DeveloperReport }
    'developer/kit/open': { args: null; result: DeveloperReport }
    'developer/kit/export': { args: DeveloperKitExport; result: DeveloperReport }
  }
}
