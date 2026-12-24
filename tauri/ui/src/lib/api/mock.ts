/** A backend for component tests: `mockBackend({ 'param/rows': () => [...] })`. */
import type { AppError, Event, ProjectId, TaskInfo } from '../../bindings/contract'
import type { TaskResult } from '../../bindings/sb-contract/task'
import { ApiError } from './error'
import type { AppCommands, AppTasks, ProjectCommands, ProjectTasks } from './index'
import { kindOf } from './send'
import { setTransport, type Call } from './transport'

type Commands = ProjectCommands & ProjectTasks & AppCommands & AppTasks

/** For each command its answer, which may come later. A task's handler gives its result and can report progress. */
export type MockHandlers = {
  [K in keyof Commands]?: Commands[K] extends { args: infer A; result: infer R }
    ? (args: A, context: MockContext) => R | Promise<R>
    : never
}

export interface MockContext {
  /** Null for commands of the app. */
  project: ProjectId | null
  /** In a task: tells of its progress, from 0 to 1. */
  progress(part: number, message?: string): void
}

export interface Mock {
  /** Every call so far, but those that `startTask` makes to follow its task. */
  readonly calls: Call[]
  /** Sends an event as Rust would. */
  emit(event: Event): void
  /** Adds or replaces answers. */
  use(handlers: MockHandlers): void
}

type Result = Exclude<TaskResult, { kind: 'Bytes' }> | { kind: 'Bytes'; bytes: ArrayBuffer }

// Never the same twice: what still follows a task of an earlier test would take the result of a later one
let nextTask = 1

/** Lasts until the next one. A command without a handler fails. */
export function mockBackend(first: MockHandlers = {}): Mock {
  const handlers: Record<string, ((args: never, context: MockContext) => unknown) | undefined> = { ...first }
  const calls: Call[] = []
  const tasks = new Map<number, { info: TaskInfo; result: Result }>()
  let listener: (event: Event) => void = () => {}

  async function answer(call: Call, progress: MockContext['progress'] = () => {}): Promise<unknown> {
    const handler = handlers[call.name]
    if (!handler) {
      throw new ApiError({ code: 'NotFound', message: `mockBackend has no answer for "${call.name}"`, details: null })
    }
    return copy((await handler(copy(call.args) as never, { project: call.project, progress })) ?? null)
  }

  function start(call: Call): number {
    const id = nextTask++
    const info: TaskInfo = {
      id,
      project: call.project,
      command: call.name,
      title: '',
      progress: null,
      message: '',
      state: 'Running',
    }
    tasks.set(id, { info, result: { kind: 'Pending' } })
    const progress = (part: number, message = '') => listener({ kind: 'task', ...info, progress: part, message })
    answer(call, progress).then(
      (result) => {
        const bytes = result instanceof ArrayBuffer
        finish(id, 'Done', bytes ? { kind: 'Bytes', bytes: result } : { kind: 'Done', result })
      },
      (error: unknown) => finish(id, 'Failed', { kind: 'Failed', error: plain(error) }),
    )
    return id
  }

  function finish(id: number, state: TaskInfo['state'], result: Result) {
    const task = tasks.get(id)
    if (task?.result.kind !== 'Pending') return
    task.result = result
    listener({ kind: 'task', ...task.info, state })
  }

  /** The commands that follow a task are part of the mock. */
  function follow(name: string, args: unknown): unknown {
    const id = (args as { task: number }).task
    const task = tasks.get(id)
    if (!task) throw new ApiError({ code: 'NotFound', message: 'There is no such task', details: null })
    if (name === 'task/cancel') {
      const error = { code: 'Cancelled' as const, message: 'Cancelled', details: null }
      finish(id, 'Cancelled', { kind: 'Failed', error })
      return null
    }
    if (task.result.kind === 'Done' || task.result.kind === 'Failed') tasks.delete(id)
    return task.result.kind === 'Bytes' ? { kind: 'Bytes' } : task.result
  }

  async function call(call: Call): Promise<unknown> {
    if ((call.name === 'task/result' || call.name === 'task/cancel') && !handlers[call.name]) {
      return follow(call.name, call.args)
    }
    calls.push(call)
    return kindOf(call.name) === 'task' ? start(call) : answer(call)
  }

  async function bytes(call: Call): Promise<ArrayBuffer> {
    const task = tasks.get((call.args as { task: number } | null)?.task ?? 0)
    if (call.name === 'task/bytes' && task?.result.kind === 'Bytes') return task.result.bytes
    calls.push(call)
    return (await answer(call)) as ArrayBuffer
  }

  setTransport({
    call,
    bytes,
    listen: async (event) => {
      listener = event
    },
  })
  return { calls, emit: (event) => listener(event), use: (more) => void Object.assign(handlers, more) }
}

function plain(error: unknown): AppError {
  const { code, message, details } = ApiError.from(error)
  return { code, message, details }
}

/** What crosses to Rust and back is JSON, so a test must not share objects with the component. */
function copy(value: unknown): unknown {
  return value instanceof ArrayBuffer || value === undefined ? value : JSON.parse(JSON.stringify(value))
}
