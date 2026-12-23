import type { TaskId, TaskInfo } from '../../bindings/contract'
import type { TaskResult } from '../../bindings/sb-contract/task'
import { ApiError } from './error'
import { connected, onEvent, onMissedEvents } from './events'
import { send, sendForBytes } from './send'
import type { Call } from './transport'

export interface TaskOptions {
  /** Progress and message, at most every 50 ms. */
  onprogress?: (info: TaskInfo) => void
}

export interface Task<R> {
  /** The result. Fails with the code `Cancelled` when the task was cancelled. */
  readonly done: Promise<R>
  /** Asks it to stop. `done` fails when it has. */
  cancel(): Promise<void>
}

export function runTask<R>(call: Call, options: TaskOptions = {}): Task<R> {
  const started = connected().then(() => begin(call, options))
  const done = started.then(({ result }) => result) as Promise<R>
  return {
    done,
    cancel: async () => {
      const { id } = await started
      try {
        await send({ name: 'task/cancel', project: null, args: { task: id } })
      } catch (error) {
        // It was done already
        if (ApiError.from(error).code !== 'NotFound') throw error
      }
    },
  }
}

async function begin(call: Call, { onprogress }: TaskOptions): Promise<{ id: TaskId; result: Promise<unknown> }> {
  let id: TaskId | undefined
  let wake = () => {}
  // The first events can arrive before the id does
  const early: TaskInfo[] = []
  const see = (info: TaskInfo) => {
    if (info.id !== id) return
    if (['Done', 'Failed', 'Cancelled'].includes(info.state)) wake()
    else onprogress?.(info)
  }
  const stop = [
    onEvent('task', (info) => {
      if (id === undefined) early.push(info)
      else see(info)
    }),
    onMissedEvents(() => wake()),
  ]
  const end = () => stop.forEach((off) => off())
  try {
    id = (await send(call)) as TaskId
  } catch (error) {
    end()
    throw error
  }
  early.forEach(see)

  const fetchResult = async () => {
    try {
      for (;;) {
        // Before asking, so that an end between the answer and the wait isn't missed
        const next = new Promise<void>((resolve) => (wake = resolve))
        const answer = (await send({ name: 'task/result', project: null, args: { task: id } })) as TaskResult
        if (answer.kind === 'Done') return answer.result
        if (answer.kind === 'Bytes')
          return await sendForBytes({ name: 'task/bytes', project: null, args: { task: id } })
        if (answer.kind === 'Failed') throw new ApiError(answer.error)
        await next
      }
    } finally {
      end()
    }
  }
  return { id, result: fetchResult() }
}
