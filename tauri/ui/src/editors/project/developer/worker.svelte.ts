import { ApiError, type Task, type TaskOptions, type TaskInfo } from '$lib/api'
import { finishEdits } from '$lib/kit'
import { report } from '$lib/shell'
import type { DeveloperReport } from '../../../bindings/ed-tools/developer'

/** Own a single cancellable task at a time, including any retained result. */
export class Worker {
  running = $state(false)
  error = $state.raw<ApiError>()
  result = $state.raw<DeveloperReport>()
  info = $state.raw<TaskInfo>()
  round = $state(0)
  #task?: Task<DeveloperReport>
  #closed = false
  #cancelled = false
  #saving = new Set<Promise<void>>()

  /** A path editor may commit when a user clicks a command. Wait for the
   * settings command to finish before opening an archive with that path. */
  async save(change: Promise<void>) {
    this.#saving.add(change)
    try {
      await change
    } finally {
      this.#saving.delete(change)
    }
  }

  async run(start: (options: TaskOptions) => Task<DeveloperReport>) {
    if (this.running || this.#closed) return
    finishEdits()
    this.info = this.error = this.result = undefined
    this.#cancelled = false
    this.running = true
    try {
      await Promise.all(this.#saving)
      if (this.#closed || this.#cancelled) return
      const task = start({
        onprogress: (info) => {
          if (this.#task === task) this.info = info
        },
      })
      this.#task = task
      const answer = await task.done
      if (!this.#closed) this.result = answer
    } catch (error) {
      const failure = ApiError.from(error)
      if (!this.#closed && failure.code !== 'Cancelled') this.error = failure
    } finally {
      if (!this.#closed) {
        this.#task = undefined
        this.running = false
        this.round++
      }
    }
  }

  cancel() {
    this.#cancelled = true
    void this.#task?.cancel().catch(report)
  }

  close() {
    this.#closed = true
    this.cancel()
    this.#task = undefined
  }
}
