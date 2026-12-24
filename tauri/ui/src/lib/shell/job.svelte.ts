import { ApiError, type Task, type TaskInfo, type TaskOptions } from '$lib/api'
import { report } from './report'

/** A task that a new one takes the place of. */
export class Job<R = unknown> {
  running = $state(false)
  info = $state.raw<TaskInfo>()
  error = $state.raw<ApiError>()
  /** Goes up when one ends: what it left in Rust is asked for again. */
  round = $state(0)
  #task: Task<R> | undefined

  /** Why it failed. Undefined also when it was cancelled. */
  async run(start: (options: TaskOptions) => Task<R>): Promise<ApiError | undefined> {
    this.cancel()
    const task: Task<R> = start({ onprogress: (info) => void (this.#task === task && (this.info = info)) })
    this.#task = task
    this.info = this.error = undefined
    this.running = true
    let failure: ApiError | undefined
    try {
      await task.done
    } catch (reason) {
      const error = ApiError.from(reason)
      if (error.code !== 'Cancelled') failure = error
    }
    if (this.#task === task) {
      this.#task = undefined
      this.error = failure
      this.running = false
      this.round++
    }
    return failure
  }

  cancel() {
    this.#task?.cancel().catch(report)
  }
}
