// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { TaskId } from '../contract'

export type PortLine = { warning: boolean, text: string, };

export type PortLog = { lines: Array<PortLine>, reportPath: string | null, };

export type PortMaps = { source: Array<string>, target: Array<string>, };

export type PortPair = { id: string, source: ProjectType, target: ProjectType, suffix: string, sourceMapKey: string, lightShell: boolean, breakables: boolean, objects: boolean, };

export type PortProjects = { pairs: Array<PortPair>, name: string, path: string, projects: Array<PortSource>, };

export type PortReport = { reportPath: string, files: number, rows: number, notes: Array<string>, warnings: Array<string>, };

export type PortRequest = { source: string, sourceMap: string, targetMap: string, offset: [number, number, number], clearTarget: boolean, collision: boolean, objects: boolean, breakables: boolean, lightShell: boolean, };

export type PortSelection = { source: string, };

export type PortSource = { guid: string, name: string, path: string, data: string, pair: string, };

/**
 * The game of a project. In files and on the page it is the number the C# program uses.
 */
export type ProjectType = number;

export type TaskArgs = { task: TaskId, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/port/projects': 'query',
  'map/port/params-ready': 'query',
  'map/port/log': 'query',
  'map/port/maps': 'task',
  'map/port/run': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/port/projects': { args: null; result: PortProjects }
    'map/port/params-ready': { args: null; result: boolean }
    'map/port/log': { args: TaskArgs; result: PortLog }
  }
  interface ProjectTasks {
    'map/port/maps': { args: PortSelection; result: PortMaps }
    'map/port/run': { args: PortRequest; result: PortReport }
  }
}
