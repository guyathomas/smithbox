/**
 * The page's way to Rust (tauri/docs/architecture/backend.md §4). The commands and their types come from
 * `src/bindings`, which adds to the four interfaces here; a wrong name or argument doesn't compile.
 */
import type { ProjectId } from '../../bindings/contract'
import { getScope, setScope } from './scope'
import { send, sendForBytes } from './send'
import { runTask, type Task, type TaskOptions } from './task'

// They must be declared in this file, or the bindings couldn't add to them
/** Queries and edits of a project. */
export interface ProjectCommands {}
/** What takes longer in a project. */
export interface ProjectTasks {}
/** Queries and edits that need no project. */
export interface AppCommands {}
export interface AppTasks {}

/** The names of the commands that answer with bytes, and of the others. */
type BytesOf<C> = { [K in keyof C]: C[K] extends { result: ArrayBuffer } ? K : never }[keyof C]
type JsonOf<C> = Exclude<keyof C, BytesOf<C>>
type ResultOf<C, K extends keyof C> = C[K] extends { result: infer R } ? R : never
type ArgsOf<C, K extends keyof C> = C[K] extends { args: infer A } ? A : never
/** No arguments at all for a command without any. */
type Given<A, More extends unknown[] = []> = [A] extends [null] ? [args?: null, ...More] : [args: A, ...More]

/** The commands for one project. It stays that project when the user shows another one. */
export interface ProjectApi {
  readonly id: ProjectId
  call<K extends JsonOf<ProjectCommands>>(
    name: K,
    ...args: Given<ArgsOf<ProjectCommands, K>>
  ): Promise<ResultOf<ProjectCommands, K>>
  bytes<K extends BytesOf<ProjectCommands>>(name: K, ...args: Given<ArgsOf<ProjectCommands, K>>): Promise<ArrayBuffer>
  startTask<K extends keyof ProjectTasks>(
    name: K,
    ...args: Given<ArgsOf<ProjectTasks, K>, [options?: TaskOptions]>
  ): Task<ResultOf<ProjectTasks, K>>
}

export function projectApi(id: ProjectId): ProjectApi {
  return {
    id,
    call: (name, ...[args]) => send({ name, project: id, args: args ?? null }) as Promise<never>,
    bytes: (name, ...[args]) => sendForBytes({ name, project: id, args: args ?? null }),
    startTask: (name, ...[args, options]) => runTask({ name, project: id, args: args ?? null }, options),
  }
}

export function callApp<K extends JsonOf<AppCommands>>(
  name: K,
  ...[args]: Given<ArgsOf<AppCommands, K>>
): Promise<ResultOf<AppCommands, K>> {
  return send({ name, project: null, args: args ?? null }) as Promise<never>
}

export function startAppTask<K extends keyof AppTasks>(
  name: K,
  ...[args, options]: Given<ArgsOf<AppTasks, K>, [options?: TaskOptions]>
): Task<ResultOf<AppTasks, K>> {
  return runTask({ name, project: null, args: args ?? null }, options)
}

/** Makes this the project of all components inside. The shell does it for each open project. */
export function provideProject(id: ProjectId): ProjectApi {
  return setScope(projectApi(id))
}

/** The project a panel belongs to. Call it while the component is made. */
export function useProject(): ProjectApi {
  const api = getScope()
  if (!api) throw new Error('useProject() needs a component inside <ProjectScope>')
  return api
}

export { ApiError } from './error'
export { connected, onAnyEvent, onEvent, onMissedEvents, type EventOf } from './events'
export * as platform from './platform'
export { default as ProjectScope } from './ProjectScope.svelte'
export { resource, type Resource, type ResourceOptions } from './resource.svelte'
export type { Task, TaskOptions } from './task'
export type * from '../../bindings/contract'
