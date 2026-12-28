import { ApiError, type Task, type TaskInfo } from '$lib/api'
import type { BehaviorMergeKind, BehaviorMergeInput, BehaviorMergeResult } from '../../../bindings/ed-havok/merge'

export class Picker {
  path = $state('')
  entry = $state('')
  entries = $state.raw<string[]>([])

  get input(): BehaviorMergeInput | null {
    return this.path && this.entry ? { path: this.path, entry: this.entry } : null
  }
}

export class MergeForm {
  readonly source = new Picker()
  readonly base = new Picker()
  external = $state(false)
  text = $state('')
  filter = $state<BehaviorMergeKind | 'All' | 'Selected' | 'Unresolved'>('All')
  resultFile = $state('')
  result = $state.raw<BehaviorMergeResult>()
  running = $state(false)
  info = $state.raw<TaskInfo>()
  error = $state.raw<ApiError>()
  task = $state.raw<Task<unknown>>()
  round = $state(0)

  async act(work: () => Promise<void>) {
    if (this.running) return
    this.running = true
    this.error = undefined
    try {
      await work()
    } catch (reason) {
      const error = ApiError.from(reason)
      if (error.code !== 'Cancelled') this.error = error
    } finally {
      this.round++
      this.info = undefined
      this.task = undefined
      this.running = false
    }
  }

  async wait<T>(task: Task<T>) {
    this.task = task
    return task.done
  }
}
