// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, ErrorCode, ProjectId, TaskId, TaskInfo, TaskState } from '../contract'

export type TaskArgs = { task: TaskId, };

/**
 * The answer of `task/result`.
 */
export type TaskResult = { "kind": "Pending" } | { "kind": "Done", result: unknown, } | { "kind": "Bytes" } | { "kind": "Failed", error: AppError, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'task/list': 'query',
  'task/cancel': 'query',
  'task/result': 'query',
  'task/bytes': 'query',
} as const

declare module '$lib/api' {
  interface AppCommands {
    'task/list': { args: null; result: Array<TaskInfo> }
    'task/cancel': { args: TaskArgs; result: null }
    'task/result': { args: TaskArgs; result: TaskResult }
    'task/bytes': { args: TaskArgs; result: ArrayBuffer }
  }
}
